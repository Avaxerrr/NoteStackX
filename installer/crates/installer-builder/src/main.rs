#![forbid(unsafe_code)]
use anyhow::{Context, Result, ensure};
use clap::{Parser, ValueEnum};
use installer_core::{Config, MAX_TOTAL, Manifest, hash, read_package, seal};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, ValueEnum)]
enum Action {
    Init,
    Schema,
    Validate,
    Plan,
    Build,
}

#[derive(Parser)]
#[command(
    version,
    about = "Build an offline Windows x64 setup from an explicit list of files."
)]
struct Args {
    #[arg(value_enum)]
    action: Action,
    #[arg(long, default_value = "installer.toml")]
    config: PathBuf,
    /// Payload directory, defaults to the configuration's parent.
    #[arg(long)]
    source: Option<PathBuf>,
    /// Runtime template, defaults to installer-runtime.exe beside this tool.
    #[arg(long)]
    runtime: Option<PathBuf>,
    #[arg(long)]
    output: Option<PathBuf>,
    #[arg(long)]
    json: bool,
}

fn check_exe(file: &mut File) -> Result<()> {
    let mut head = [0; 64];
    file.read_exact(&mut head)?;
    ensure!(head.starts_with(b"MZ"), "Expected a Windows executable");
    file.seek(SeekFrom::Start(
        u32::from_le_bytes(head[60..].try_into()?) as u64
    ))?;
    let mut pe = [0; 26];
    file.read_exact(&mut pe)?;
    ensure!(
        pe.starts_with(b"PE\0\0\x64\x86") && pe[23] & 32 == 0 && pe[24..] == [11, 2],
        "Expected a Windows x64 executable"
    );
    file.rewind()?;
    Ok(())
}
fn payload(base: &Path, name: &str) -> Result<File> {
    let mut path = base.to_path_buf();
    for part in name.split('/') {
        path.push(part);
        let meta = fs::symlink_metadata(&path)
            .with_context(|| format!("Missing payload entry: {name}"))?;
        ensure!(!meta.is_symlink(), "Linked payload files are not allowed");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "Reparse point in payload"
            );
        }
    }
    ensure!(path.is_file(), "Expected a regular file");
    File::open(path).map_err(Into::into)
}
fn run(args: &Args) -> Result<Value> {
    if matches!(args.action, Action::Schema) {
        return Ok(installer_core::schema());
    }
    if matches!(args.action, Action::Init) {
        let mut file = File::create_new(&args.config)?;
        file.write_all(include_bytes!("../template.toml"))?;
        return Ok(json!({"success":true,"config":args.config}));
    }
    let config: Config = toml::from_str(&fs::read_to_string(&args.config)?)?;
    config.validate()?;
    let source = args
        .source
        .as_deref()
        .unwrap_or_else(|| args.config.parent().unwrap());
    let mut entries = vec![];
    let mut sum = 0;
    for name in &config.payload.files {
        let mut file = payload(source, name)?;
        if name == &config.app.executable {
            check_exe(&mut file)?;
        }
        ensure!(
            file.metadata()?.len() <= MAX_TOTAL - sum,
            "Payload exceeds 2 GiB"
        );
        let item = hash(file.take(MAX_TOTAL - sum + 1))?;
        sum += item.bytes;
        ensure!(sum <= MAX_TOTAL, "Payload exceeds 2 GiB");
        entries.push(item);
    }
    let index = Manifest { config, entries };
    index.validate()?;
    let mut report = json!({"schema_version":1,"success":true,"product":index.config.app.name,
        "version":index.config.app.version,"files":index.entries.len(),"installed_payload_bytes":sum});
    if matches!(args.action, Action::Plan) {
        report["manifest"] = json!(index);
    }
    if matches!(args.action, Action::Build) {
        let output = args
            .output
            .clone()
            .unwrap_or_else(|| PathBuf::from(format!("{}-Setup.exe", index.config.app.name)));
        ensure!(
            !output.try_exists()?,
            "Output already exists. Choose a new path."
        );
        let runtime = args
            .runtime
            .clone()
            .unwrap_or(std::env::current_exe()?.with_file_name("installer-runtime.exe"));
        let mut stub = File::open(runtime).context("Build installer-runtime first")?;
        check_exe(&mut stub)?;
        ensure!(
            read_package(&mut stub).is_err(),
            "Use an unpackaged runtime"
        );
        stub.rewind()?;
        let mut dest = tempfile::NamedTempFile::new_in(output.parent().unwrap())?;
        let offset = io::copy(&mut stub, &mut dest)?;
        let mut encoder = zstd::Encoder::new(&mut dest, 9)?;
        for (name, entry) in index.config.payload.files.iter().zip(&index.entries) {
            let mut file = payload(source, name)?;
            ensure!(
                hash(&mut file)? == *entry,
                "Source changed during packaging"
            );
            file.rewind()?;
            ensure!(
                io::copy(&mut file.take(entry.bytes + 1), &mut encoder)? == entry.bytes,
                "File size changed"
            );
        }
        encoder.finish()?;
        seal(&mut dest, offset, &index)?;
        dest.as_file().sync_all()?;
        let package = read_package(&mut dest)?;
        ensure!(package.index == index, "Package verification failed");
        dest.seek(SeekFrom::Start(offset))?;
        let mut stream = zstd::Decoder::new((&mut dest).take(package.compressed))?;
        for entry in &index.entries {
            ensure!(
                hash((&mut stream).take(entry.bytes))? == *entry,
                "Packed file verification failed"
            );
        }
        drop(stream);
        dest.rewind()?;
        report["sha256"] = json!(hash(&mut dest)?.sha256);
        dest.persist_noclobber(&output)?;
        report["output"] = json!(output);
    }
    Ok(report)
}
fn main() {
    let args = Args::try_parse().unwrap_or_else(|e| {
        if e.use_stderr() && std::env::args_os().any(|s| s == "--json") {
            println!(
                "{}",
                json!({"schema_version":1,"success":false,"error":e.to_string()})
            );
            std::process::exit(2);
        }
        e.exit()
    });
    match run(&args) {
        Ok(result) => println!(
            "{}",
            if args.json {
                result.to_string()
            } else {
                serde_json::to_string_pretty(&result).unwrap()
            }
        ),
        Err(e) => {
            if args.json {
                println!("{}", json!({"success":false,"error":format!("{e:#}")}))
            } else {
                eprintln!("{e:#}")
            }
            std::process::exit(1)
        }
    }
}

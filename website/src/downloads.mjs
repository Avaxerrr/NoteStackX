export const repo = 'https://github.com/Avaxerrr/NoteStackX';

const formats = [
  {name:'Windows installer', suffix:'Installer.exe',
    copy:'Choose shortcuts and the file types to open with NoteStackX.'},
  {name:'Portable EXE', suffix:'Portable.exe',
    copy:'Run a single file from a writable folder or USB drive.'},
  {name:'Portable ZIP', suffix:'Portable.zip',
    copy:'Extract the portable editor, offline guides and license notices together.'}
];

export function downloads(metadata) {
  const version = metadata.tag_name;
  if (metadata.draft || metadata.prerelease || !/^v\d+\.\d+\.\d+$/.test(version)) {
    throw Error('Expected a stable NoteStackX release');
  }
  const editions = formats.map(item => {
    const name = 'NoteStackX-' + item.suffix;
    const bytes = metadata.assets.find(file => file.name === name)?.size;
    if (!Number.isSafeInteger(bytes) || bytes <= 0) throw Error('Missing or empty ' + name);
    const url = repo + '/releases/download/' + version + '/' + name;
    return {...item, bytes, url, size:(bytes / 1048576).toFixed(1) + ' MiB'};
  });
  return {version, editions, release:repo + '/releases/tag/' + version};
}

// Keep local review builds usable offline. Pages always resolves the live stable release.
const preview = {
  tag_name:'v0.1.1',
  assets:[
    {name:'NoteStackX-Installer.exe',size:9116188},
    {name:'NoteStackX-Portable.exe',size:19219456},
    {name:'NoteStackX-Portable.zip',size:8650571}
  ]
};

async function latest() {
  const headers = {Accept:'application/vnd.github+json'};
  if (process.env.GH_TOKEN) headers.Authorization = 'Bearer ' + process.env.GH_TOKEN;
  const response = await fetch('https://api.github.com/repos/Avaxerrr/NoteStackX/releases/latest', {headers});
  if (!response.ok) throw Error('NoteStackX release lookup failed (' + response.status + ')');
  return response.json();
}

export const {version, editions, release} = downloads(process.env.NSX_LIVE_RELEASE === '1' ? await latest() : preview);

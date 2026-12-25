export const repo = 'https://github.com/Avaxerrr/NoteStackX';
export const version = 'v0.1.1';
export const release = repo + '/releases/tag/' + version;
const base = repo + '/releases/download/' + version + '/NoteStackX-';

export const editions = [
  {name:'Windows installer', suffix:'Installer.exe', bytes:9116188,
    copy:'Choose shortcuts and the file types to open with NoteStackX.'},
  {name:'Portable EXE', suffix:'Portable.exe', bytes:19219456,
    copy:'Run a single file from a writable folder or USB drive.'},
  {name:'Portable ZIP', suffix:'Portable.zip', bytes:8650571,
    copy:'Extract the portable editor, offline guides and license notices together.'}
].map(item=>({...item, url:base + item.suffix, size:(item.bytes / 1048576).toFixed(1) + ' MiB'}));

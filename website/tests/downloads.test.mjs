import test from 'node:test';
import assert from 'node:assert/strict';
import {editions, version} from '../src/downloads.mjs';

test('links to the installer and both portable editions',()=>{
  assert.match(version,/^v\d+\.\d+\.\d+$/);
  assert.deepEqual(editions.map(item=>item.url),['Installer.exe','Portable.exe','Portable.zip'].map(file=>
    'https://github.com/Avaxerrr/NoteStackX/releases/download/'+version+'/NoteStackX-'+file));
  for(const item of editions) assert.ok(item.bytes>0);
});
test('release size labels use binary units',()=>{
  for(const item of editions) assert.equal(item.size,(item.bytes/1024/1024).toFixed(1)+' MiB');
});

import test from 'node:test';
import assert from 'node:assert/strict';
import {downloads, editions, version} from '../src/downloads.mjs';

test('links to the installer and both portable editions',()=>{
  assert.match(version,/^v\d+\.\d+\.\d+$/);
  assert.deepEqual(editions.map(item=>item.url),['Installer.exe','Portable.exe','Portable.zip'].map(file=>
    'https://github.com/Avaxerrr/NoteStackX/releases/download/'+version+'/NoteStackX-'+file));
  for(const item of editions) assert.ok(item.bytes>0);
});
test('release size labels use binary units',()=>{
  for(const item of editions) assert.equal(item.size,(item.bytes/1024/1024).toFixed(1)+' MiB');
});

test('resolve a complete stable release and reject partial or prerelease uploads',()=>{
  const assets=editions.map(item=>({name:'NoteStackX-'+item.suffix,size:1048576}));
  const metadata={tag_name:'v1.2.3',assets};
  const result=downloads(metadata);
  assert.equal(result.editions[1].size,'1.0 MiB');
  assert.ok(result.editions.every(item=>item.url.includes('/v1.2.3/')));
  for(const change of [{draft:true},{prerelease:true},{tag_name:'latest'},{assets:assets.slice(1)},{assets:assets.map(item=>({...item,size:0}))}]){
    assert.throws(()=>downloads({...metadata,...change}));
  }
});

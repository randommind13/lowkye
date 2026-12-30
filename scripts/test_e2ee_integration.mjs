import test from 'node:test';
import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {createServer} from 'node:net';
import * as C from '../web/e2ee.mjs';
import {OwnerKeys,RoomKeys,messageContext,messageId} from '../web/keys.mjs';
class MemoryStore{constructor(){this.data=new Map();}async get(k){return this.data.get(k);}async put(k,v){this.data.set(k,v);}}
async function freePort(){const server=createServer();await new Promise(r=>server.listen(0,'127.0.0.1',r));const port=server.address().port;await new Promise(r=>server.close(r));return port;}
function client(origin){let cookie='';const sent=[];const api=async(path,data)=>{sent.push({path,data});const response=await fetch(origin+'/api/'+path,{method:data?'POST':'GET',headers:{Origin:origin,...(cookie?{Cookie:cookie}:{}),...(data?{'Content-Type':'application/json'}:{})},body:data?JSON.stringify(data):undefined});const set=response.headers.get('set-cookie');if(set)cookie=set.split(';')[0];const result=await response.json();if(!response.ok){const e=Error(result.error);e.status=response.status;throw e;}return result;};return {api,sent,headers:()=>({Cookie:cookie})};}
const expectedStatus=status=>e=>e.status===status;
test('two real host sessions pair, then exchange opaque text/media with a guest and preserve E2EE across reset', {timeout:45000},async()=>{
 const directory=await mkdtemp(join(tmpdir(),'lowkye-e2ee-test-')),port=await freePort(),origin='http://127.0.0.1:'+port;
 const binary=process.env.LOWKYE_TEST_BIN||join(process.env.CARGO_TARGET_DIR||resolve('target'),'debug','lowkye');let child;
 try{
  const init=spawnSync(binary,['init','--data',directory,'--origin',origin,'--owner-name','Test'],{encoding:'utf8'});assert.equal(init.status,0,'temporary native initialization failed');
  const owner=(await readFile(join(directory,'owner-link.txt'),'utf8')).split('#key=')[1];
  child=spawn(binary,['serve','--data',directory,'--bind','127.0.0.1:'+port],{stdio:'ignore'});
  let ready=false;for(let n=0;n<100;n++){try{const r=await fetch(origin+'/healthz');if(r.ok){ready=true;break;}}catch{}await new Promise(r=>setTimeout(r,25));}assert(ready,'temporary native server did not start');
  const html=await (await fetch(origin+'/host')).text();assert(html.includes('type="module"'));assert(!html.includes('/api/export'));assert(!html.includes(owner));
  for(const path of ['/e2ee.mjs','/keys.mjs','/images.mjs']){const asset=await fetch(origin+path);assert.equal(asset.status,200);assert.equal(asset.headers.get('cache-control'),'no-store');assert(asset.headers.get('content-type').includes('javascript'));}
  const hostOne=client(origin),hostTwo=client(origin),guest=client(origin);
  await hostOne.api('auth',{owner});await hostTwo.api('auth',{owner});
  await hostOne.api('send',{text:'LEGACY_TEST_MARKER'});
  const store1=new MemoryStore(),store2=new MemoryStore(),gstore=new MemoryStore();
  const pkeys=new OwnerKeys((a,d)=>hostOne.api('owner/crypto/'+a,d),store1),xkeys=new OwnerKeys((a,d)=>hostTwo.api('owner/crypto/'+a,d),store2);
  await pkeys.register();await xkeys.register();
  const pending=await pkeys.status(true),target=Object.entries(pending.vault.devices).find(([id])=>id!==pending.session)[0];
  await assert.rejects(pkeys.pair(target,'wrong-fingerprint'));
  await pkeys.pair(target,await xkeys.ownFingerprint());assert((await xkeys.status(true)).ready);
  assert(await xkeys.master());
  const substituted=new OwnerKeys(async(a,d)=>{const result=await hostOne.api('owner/crypto/'+a,d);if(a==='status'){result.vault.check={...result.vault.check,iv:C.encode64(new Uint8Array(12))};}return result;},store1);
  await assert.rejects(substituted.status(true),/thay đổi/);
  const firstDevice=await pkeys.device();assert.equal(firstDevice.privateKey.extractable,false);await assert.rejects(crypto.subtle.exportKey('pkcs8',firstDevice.privateKey));
  const rooms1=new RoomKeys(pkeys,store1),rooms2=new RoomKeys(xkeys,store2),guestRooms=new RoomKeys(null,gstore);
  await rooms1.enable('main',hostOne.api);let s=await hostOne.api('state');assert(s.crypto.enabled);assert.equal(s.messages[0].text,'LEGACY_TEST_MARKER');assert.equal(s.messages[0].sealed,null);
  await assert.rejects(hostOne.api('send',{text:'PLAINTEXT_MUST_REJECT'}),expectedStatus(400));
  await assert.rejects(hostOne.api('owner/invite',{slot:1}),expectedStatus(409));
  const invitation=await rooms1.invitation('main',s,hostOne.api,1,false,1),fragment=new URLSearchParams(invitation.link.split('#')[1]),accessSecret=fragment.get('ek');assert(accessSecret);
  await guest.api('auth',{invite:fragment.get('k')});let gs=await guest.api('state');await guestRooms.saveGuest('main',gs.me.grant,accessSecret);
  s=await hostOne.api('state');const epoch=s.crypto.current_epoch,key=await rooms1.key('main',s,epoch),id=messageId();
  const sealed={epoch,text:await C.encryptText(key,'E2EE_TEST_MARKER',messageContext('main',epoch,id,0,'text')),image_iv:null};
  await hostOne.api('send',{id,sealed});gs=await guest.api('state');let m=gs.messages.at(-1);assert.equal(m.text,'');assert(!JSON.stringify(gs).includes('E2EE_TEST_MARKER'));
  assert.equal(await C.decryptText(await guestRooms.key('main',gs,epoch),m.sealed.text,messageContext('main',epoch,m.id,m.slot,'text')),'E2EE_TEST_MARKER');
  const xs=await hostTwo.api('state');assert.equal(await C.decryptText(await rooms2.key('main',xs,epoch),m.sealed.text,messageContext('main',epoch,m.id,m.slot,'text')),'E2EE_TEST_MARKER');
  const imageId=messageId(),opaqueJpegBytes=Uint8Array.of(255,216,255,192,0,17,8,0,1,0,1,3,1,17,0,2,17,0,3,17,0,255,217),image=await C.encryptBytes(await guestRooms.key('main',gs,epoch),opaqueJpegBytes,messageContext('main',epoch,imageId,1,'image'));
  await guest.api('send',{id:imageId,sealed:{epoch,text:null,image_iv:image.iv},cipher_image:image.ciphertext});
  s=await hostOne.api('state');m=s.messages.at(-1);const media=await fetch(origin+m.image,{headers:hostOne.headers()});assert.equal(media.headers.get('content-type'),'application/octet-stream');
  assert.deepEqual(await C.decryptImageBytes(key,m.sealed.image_iv,new Uint8Array(await media.arrayBuffer()),messageContext('main',epoch,m.id,1,'image')),opaqueJpegBytes);
  assert(!JSON.stringify(hostOne.sent).includes(accessSecret),'guest access secret must never enter server payloads');
  const separate=await hostOne.api('rooms',{name:'Separate encrypted room',guests:1,e2ee:true});const scoped=(p,d)=>hostOne.api('r/'+separate.id+'/'+p,d);
  await rooms1.enable(separate.id,scoped);const separateState=await scoped('state');const separateEpoch=separateState.crypto.current_epoch,separateId=messageId(),separateKey=await rooms1.key(separate.id,separateState,separateEpoch);
  await scoped('send',{id:separateId,sealed:{epoch:separateEpoch,text:await C.encryptText(separateKey,'OTHER_ROOM',messageContext(separate.id,separateEpoch,separateId,0,'text')),image_iv:null}});
  const device=s.sessions.find(x=>x.slot===1).id;await hostOne.api('revoke',{id:device});await assert.rejects(guest.api('state'),expectedStatus(401));s=await hostOne.api('state');assert(s.crypto.needs_rekey);
  await assert.rejects(hostOne.api('send',{id:messageId(),sealed}),expectedStatus(409));await rooms1.rekey('main',s,hostOne.api);s=await hostOne.api('state');assert(!s.crypto.needs_rekey);assert.notEqual(s.crypto.current_epoch,epoch);
  await assert.rejects(hostOne.api('revoke',{id:s.sessions.find(x=>x.slot===0&&!x.current).id}),expectedStatus(409));
  await hostOne.api('owner/reset',{owner,confirm:'DELETE ROOM'});s=await hostOne.api('state');assert(s.crypto.required);assert(!s.crypto.enabled);assert.equal(s.messages.length,0);await assert.rejects(hostOne.api('send',{text:'NO_DOWNGRADE'}),expectedStatus(409));
  await rooms2.enable('main',hostTwo.api);s=await hostOne.api('state');assert(s.crypto.enabled);assert.notEqual(s.crypto.current_epoch,epoch);assert.equal(s.sessions.filter(x=>x.slot===0).length,2);
  const retained=await scoped('state');assert.equal(retained.messages.length,1);assert(retained.crypto.enabled);
  const retainedMessage=retained.messages[0];assert.equal(await C.decryptText(await rooms2.key(separate.id,retained,retainedMessage.sealed.epoch),retainedMessage.sealed.text,messageContext(separate.id,retainedMessage.sealed.epoch,retainedMessage.id,0,'text')),'OTHER_ROOM');
  await assert.rejects(hostOne.api('export'),expectedStatus(404));await assert.rejects(client(origin).api('auth',{owner}),expectedStatus(403));
 }finally{if(child&&child.exitCode===null){child.kill('SIGTERM');await new Promise(r=>child.once('exit',r));}await rm(directory,{recursive:true,force:true});}
});


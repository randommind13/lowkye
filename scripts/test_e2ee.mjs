import test from 'node:test';
import assert from 'node:assert/strict';
import { importRoomKey, randomSecret, encryptBytes, decryptBytes, encryptText, decryptText, encode64, decode64 } from '../web/e2ee.mjs';
const context = { room:'room1', epoch:'generation1', message:'message1', slot:1, part:'text' };
test('text and normalized image bytes round-trip using non-extractable AES keys',async()=>{
  const key=await importRoomKey(randomSecret());
  assert.equal(key.extractable,false);assert.equal(key.algorithm.length,256);
  const text='Xin chào 👋 <script>alert(1)</script>';
  const sealed=await encryptText(key,text,context);
  assert.equal(await decryptText(key,sealed,context),text);
  assert(!JSON.stringify(sealed).includes('Xin chào'));
  const binary=crypto.getRandomValues(new Uint8Array(1024));
  const imageContext={...context,part:'image'};
  assert.deepEqual(await decryptBytes(key,await encryptBytes(key,binary,imageContext),imageContext),binary);
});
test('room, epoch, message id, sender and content kind are authenticated',async()=>{
  const key=await importRoomKey(randomSecret()),sealed=await encryptText(key,'private',context);
  for(const change of [{room:'room2'},{epoch:'generation2'},{message:'message2'},{slot:0},{part:'image'}]){
    await assert.rejects(decryptBytes(key,sealed,{...context,...change}));
  }
});
test('wrong key, changed ciphertext and changed nonce are rejected',async()=>{
  const key=await importRoomKey(randomSecret()),sealed=await encryptText(key,'private',context);
  await assert.rejects(decryptText(await importRoomKey(randomSecret()),sealed,context));
  for(const field of ['iv','ciphertext']){
    const changed=decode64(sealed[field],1024);changed[0]^=1;
    await assert.rejects(decryptText(key,{...sealed,[field]:encode64(changed)},context));
  }
});
test('fresh encryptions use separate nonces and malformed envelopes fail closed',async()=>{
  const key=await importRoomKey(randomSecret()),a=await encryptText(key,'same',context),b=await encryptText(key,'same',context);
  assert.notEqual(a.iv,b.iv);
  for(const changed of [{...a,v:2},{...a,iv:'bad nonce'},{...a,iv:''},{...a,ciphertext:'A'},{...a,ciphertext:'x'.repeat(12000)}])await assert.rejects(decryptText(key,changed,context));
  await assert.rejects(encryptText(key,'x'.repeat(2001),context));
  await assert.rejects(importRoomKey(new Uint8Array(16)));
});

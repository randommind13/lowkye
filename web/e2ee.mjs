// Client-side encryption primitives. No network calls or server-held key material.
// Application key exchange, revocation and activation are separate responsibilities.
const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });
const MAX_IMAGE = 2 * 1024 * 1024;
const MAX_TEXT = 8000;
function bytes(value) {
  if (!(value instanceof Uint8Array)) throw new TypeError('Expected byte array');
  return value;
}
export function encode64(value) {
  const data = bytes(value);
  if (typeof data.toBase64 === 'function') return data.toBase64({alphabet:'base64url',omitPadding:true});
  let binary = '';
  for (let i = 0; i < data.length; i += 32768) binary += String.fromCharCode(...data.subarray(i, i + 32768));
  return btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}
export function decode64(value, maximum) {
  if (typeof value !== 'string' || value.length > Math.ceil(maximum * 4 / 3) || !/^[A-Za-z0-9_-]*$/.test(value)) throw new Error('Invalid encoded data');
  let binary;
  try { binary = atob(value.replaceAll('-', '+').replaceAll('_', '/')); } catch { throw new Error('Invalid encoded data'); }
  const data = new Uint8Array(binary.length); for(let i=0;i<binary.length;i++)data[i]=binary.charCodeAt(i);
  if (data.length > maximum || encode64(data) !== value) throw new Error('Invalid encoded data');
  return data;
}
export function randomSecret() { return crypto.getRandomValues(new Uint8Array(32)); }
export async function importRoomKey(secret) {
  if (bytes(secret).length !== 32) throw new Error('Room key must contain 32 bytes');
  return crypto.subtle.importKey('raw', secret, { name: 'AES-GCM' }, false, ['encrypt', 'decrypt']);
}
function aad(context) {
  if (!context || !['room', 'epoch', 'message'].every(k => typeof context[k] === 'string' && /^[A-Za-z0-9_-]{1,128}$/.test(context[k])) || !Number.isInteger(context.slot) || context.slot < 0 || context.slot > 3 || !['text', 'image','room-key','access-key','vault-check'].includes(context.part)) throw new Error('Invalid encryption context');
  return encoder.encode(JSON.stringify(['lowkye-e2ee', 1, 'AES-256-GCM', context.room, context.epoch, context.message, context.slot, context.part]));
}
export async function encryptBytes(key, plaintext, context) {
  const associated = aad(context), data = bytes(plaintext);
  if (data.length > (context.part === 'text' ? MAX_TEXT : MAX_IMAGE)) throw new Error('Content exceeds limit');
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const ciphertext = await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: associated, tagLength: 128 }, key, data);
  return { v: 1, iv: encode64(iv), ciphertext: encode64(new Uint8Array(ciphertext)) };
}
export async function decryptBytes(key, envelope, context) {
  const associated = aad(context);
  if (!envelope || envelope.v !== 1) throw new Error('Unsupported encrypted message');
  const iv = decode64(envelope.iv, 12);
  const ciphertext = decode64(envelope.ciphertext, (context.part === 'text' ? MAX_TEXT : MAX_IMAGE) + 16);
  if (iv.length !== 12 || ciphertext.length < 16) throw new Error('Invalid encrypted message');
  try {
    return new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv, additionalData: associated, tagLength: 128 }, key, ciphertext));
  } catch { throw new Error('Không giải mã được: sai khóa hoặc nội dung đã thay đổi.'); }
}
export async function encryptText(key, text, context) {
  if (typeof text !== 'string' || [...text].length > 2000 || context.part !== 'text') throw new Error('Text exceeds limit');
  return encryptBytes(key, encoder.encode(text), context);
}
export async function decryptText(key, envelope, context) {
  if (context.part !== 'text') throw new Error('Invalid content kind');
  const text = decoder.decode(await decryptBytes(key, envelope, context));
  if ([...text].length > 2000) throw new Error('Text exceeds limit');
  return text;
}

export async function fingerprint(publicKey) { return encode64(new Uint8Array(await crypto.subtle.digest('SHA-256', encoder.encode(publicKey)))); }
export async function deviceKeyPair() {
  const pair=await crypto.subtle.generateKey({name:'RSA-OAEP',modulusLength:3072,publicExponent:new Uint8Array([1,0,1]),hash:'SHA-256'},false,['encrypt','decrypt']);
  return {privateKey:pair.privateKey,public_key:encode64(new Uint8Array(await crypto.subtle.exportKey('spki',pair.publicKey)))};
}
async function publicKey(encoded) {
  const key=await crypto.subtle.importKey('spki',decode64(encoded,800),{name:'RSA-OAEP',hash:'SHA-256'},false,['encrypt']);
  if(key.algorithm.modulusLength!==3072)throw Error('Khóa thiết bị không đúng loại');return key;
}
async function deviceLabel(vault,public_key) {return encoder.encode(JSON.stringify(['lowkye-owner-vault',1,vault,await fingerprint(public_key)]));}
export async function wrapMaster(secret,encoded,vault) {return encode64(new Uint8Array(await crypto.subtle.encrypt({name:'RSA-OAEP',label:await deviceLabel(vault,encoded)},await publicKey(encoded),bytes(secret))));}
export async function unwrapMaster(wrapped,device,vault) {
  const raw=new Uint8Array(await crypto.subtle.decrypt({name:'RSA-OAEP',label:await deviceLabel(vault,device.public_key)},device.privateKey,decode64(wrapped,384)));
  if(raw.length!==32)throw Error('Khóa host không hợp lệ');return raw;
}

export async function decryptImageBytes(key,iv,ciphertext,context){
  if(context.part!=='image'||bytes(ciphertext).length<16||ciphertext.length>MAX_IMAGE+16)throw Error('Gói ảnh vượt giới hạn');
  const nonce=decode64(iv,12);if(nonce.length!==12)throw Error('Nonce ảnh không hợp lệ');
  try{return new Uint8Array(await crypto.subtle.decrypt({name:'AES-GCM',iv:nonce,additionalData:aad(context),tagLength:128},key,ciphertext));}catch{throw Error('Không giải mã được ảnh E2EE');}
}

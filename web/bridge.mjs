// Browser capabilities only. Rust/Leptos owns the interface and interaction state.
// Keep the existing key store names, key protocol and non-extractable CryptoKeys.
import * as C from './e2ee.mjs';
import {OwnerKeys,RoomKeys,messageContext,messageId} from './keys.mjs';
import {normalizeImage,validateJpeg} from './images.mjs';

const fragment=new URLSearchParams(location.hash.slice(1));
let credential=fragment.get('key')||fragment.get('k'),guestSecret=fragment.get('ek');
const hostPath=location.pathname==='/host'||/^\/host\/pair\/[A-Za-z0-9_-]{8}$/.test(location.pathname);
let repairToken=fragment.get('repair'),repairAnchor=fragment.get('vr'),repairPending=false,repairFingerprint='';
let room=credential?(fragment.get('room')||'main'):(sessionStorage.getItem('lowkye-room')||'main');
if(location.hash)history.replaceState(null,'',hostPath?'/host':location.pathname);
addEventListener('hashchange',()=>{const next=new URLSearchParams(location.hash.slice(1));if(next.has('repair')||next.has('key')||next.has('k'))location.reload();});
let file=null,cached=null,signature='',display=[];
const urls=new Set();
const ownerKeys=new OwnerKeys((action,data)=>api('owner/crypto/'+action,data,true));
const roomKeys=new RoomKeys(ownerKeys);
const repairCode=(publicKey,vault,request)=>C.fingerprint(JSON.stringify(['lowkye-host-repair',1,request,publicKey,vault?[vault.id,vault.check.v,vault.check.iv,vault.check.ciphertext]:null]));
async function rememberRepairVault(vault){const anchor=repairAnchor||await ownerKeys.store.get('host-repair-vault-anchor');const actual=vault?await C.fingerprint(vault.id+'|'+JSON.stringify([vault.check.v,vault.check.iv,vault.check.ciphertext])):'none';if(!anchor||anchor!==actual)throw Error('Khóa không khớp link từ PC. Hãy tạo link ghép mới trên PC.');await ownerKeys.store.put('host-repair-vault-anchor',anchor);const existing=await ownerKeys.store.get('trusted-owner-vault');const expected=vault?{id:vault.id,check:JSON.stringify([vault.check.v,vault.check.iv,vault.check.ciphertext])}:null;if(existing&&(!expected||existing.id!==expected.id||existing.check!==expected.check))throw Error('Vault đã đổi; cần đối chiếu lại trên PC');if(expected)await ownerKeys.store.put('trusted-owner-vault',expected);}
const fmt=t=>new Date(t*1000).toLocaleString('vi-VN',{day:'2-digit',month:'2-digit',hour:'2-digit',minute:'2-digit'});

async function api(path,data,global=false){
  const response=await fetch('/api/'+(global||room==='main'?'':'r/'+encodeURIComponent(room)+'/')+path,{
    method:data===undefined?'GET':'POST',credentials:'same-origin',
    headers:data===undefined?{}:{'Content-Type':'application/json'},
    body:data===undefined?undefined:JSON.stringify(data)
  });
  const result=await response.json();
  if(!response.ok)throw {status:response.status,message:result.error||'Không thực hiện được yêu cầu.',code:result.code||''};
  return result;
}
function clearView(){for(const url of urls)URL.revokeObjectURL(url);urls.clear();signature='';display=[];cached=null;roomKeys.clear();file=null;}
function select(next){if(next!==room){clearView();room=next;}sessionStorage.setItem('lowkye-room',room);}

async function messages(state,canSend){
  const sig=JSON.stringify([room,state.messages,state.crypto?.keys,canSend]);
  if(signature===sig)return display;
  const next=[],nextUrls=[];
  try{
    for(const m of state.messages){
      const encrypted=!!m.sealed,item={id:m.id,name:m.name,time:fmt(m.created),mine:m.slot===state.me.slot,text:m.text,image:'',encrypted,failed:false};
      try{
        let key;
        if(encrypted){key=await roomKeys.key(room,state,m.sealed.epoch);item.text=m.sealed.text?await C.decryptText(key,m.sealed.text,messageContext(room,m.sealed.epoch,m.id,m.slot,'text')):'';}
        if(m.image){
          if(encrypted){const response=await fetch(m.image,{credentials:'same-origin'});if(!response.ok)throw Error('Không tải được ảnh.');const bytes=new Uint8Array(await response.arrayBuffer());const jpeg=await C.decryptImageBytes(key,m.sealed.image_iv,bytes,messageContext(room,m.sealed.epoch,m.id,m.slot,'image'));validateJpeg(jpeg);item.image=URL.createObjectURL(new Blob([jpeg],{type:'image/jpeg'}));nextUrls.push(item.image);}
          else item.image=m.image;
        }
      }catch{item.failed=true;item.text='Thiết bị này chưa giải mã được nội dung.';}
      next.push(item);
    }
  }catch(e){for(const url of nextUrls)URL.revokeObjectURL(url);throw e;}
  for(const url of urls)URL.revokeObjectURL(url);urls.clear();for(const url of nextUrls)urls.add(url);
  signature=sig;display=next;return display;
}
async function load(){
  let state=await api('state');
  if(cached?.epoch&&cached.epoch!==state.epoch)clearView();
  if(guestSecret&&!state.me.owner&&state.crypto?.enabled){await roomKeys.saveGuest(room,state.me.grant,guestSecret);guestSecret=null;}
  let warning='';
  if(state.me.owner&&state.crypto?.needs_rekey){try{if(await ownerKeys.master()){await roomKeys.rekey(room,state,api);state=await api('state');}}catch(e){warning=e.message;}}
  if(hostPath&&state.me.owner)credential=null;
  cached=state;
  let rooms=[],keyUi={};
  if(state.me.owner){
    state.instance_paused=(await api('owner/availability',undefined,true)).paused;
    rooms=(await api('rooms',undefined,true)).rooms;
    try{state.host_repair=await api('owner/host-repair',undefined,true);}catch(e){if(e.status!==404)throw e;state.host_repair={pending:null,devices:[]};}
    if(state.host_repair.pending?.candidate)state.host_repair.pending.fingerprint=await repairCode(state.host_repair.pending.candidate.public_key,state.host_repair.pending.vault,state.host_repair.pending.candidate.session);
    try{
      // Refresh the wrapped device-key record so the other host can decrypt
      // immediately after pairing instead of waiting for the old cache TTL.
      const status=await ownerKeys.status(true),device=await ownerKeys.device(),master=await ownerKeys.master(status);
      const registered=!!device&&Object.values(status.vault?.devices||{}).some(x=>x.public_key===device.public_key);
      keyUi={registered,ready:!!status.ready&&!!master,master:!!master,fingerprint:await ownerKeys.ownFingerprint(),peers:master?Object.entries(status.vault?.devices||{}).filter(([id,p])=>id!==status.session&&!p.wrapped_master).map(([id])=>id):[]};
    }catch(e){keyUi={error:e.message};warning=e.message;}
  }
  let canSend=!state.crypto?.required;
  if(state.crypto?.enabled&&!state.crypto.needs_rekey){try{await roomKeys.key(room,state,state.crypto.current_epoch);canSend=true;}catch{canSend=false;}}
  if(state.instance_paused)canSend=false;
  const notice=state.instance_paused?'Instance đang tạm dừng. Host có thể bật lại.':state.crypto?.enabled?(state.crypto.needs_rekey?'Chờ host cập nhật khóa phòng.':canSend?'Tin mới được mã hóa đầu cuối.':'Thiết bị này chưa có khóa giải mã.'):state.crypto?.required?'Chờ host khởi tạo khóa phòng.':'Phòng chưa bật mã hóa đầu cuối.';
  return {room,state,rooms,key_ui:keyUi,messages:await messages(state,canSend),can_send:canSend,notice,warning};
}
async function send(text){
  const state=cached;if(!state)throw Error('Phòng chưa sẵn sàng.');
  let body;
  if(state.crypto?.enabled){
    if(state.crypto.needs_rekey)throw Error('Chờ host cập nhật khóa.');
    const id=messageId(),key=await roomKeys.key(room,state,state.crypto.current_epoch),sealed={epoch:state.crypto.current_epoch,text:null,image_iv:null};body={id,sealed};
    if(text.trim())sealed.text=await C.encryptText(key,text,messageContext(room,sealed.epoch,id,state.me.slot,'text'));
    if(file){const jpeg=await normalizeImage(file),encrypted=await C.encryptBytes(key,jpeg,messageContext(room,sealed.epoch,id,state.me.slot,'image'));body.cipher_image=encrypted.ciphertext;sealed.image_iv=encrypted.iv;}
    if(!sealed.text&&!file)throw Error('Viết tin nhắn hoặc chọn một ảnh.');
  }else{
    if(state.crypto?.required)throw Error('Phòng yêu cầu khóa E2EE.');
    body={text};if(file){if(file.size>state.max_image)throw Error('Ảnh vượt giới hạn.');body.image=C.encode64(new Uint8Array(await file.arrayBuffer()));}
  }
  await api('send',body);file=null;
}
export async function dispatch(action,encoded='{}'){
  const data=JSON.parse(encoded);let result={};
  try{
    switch(action){
      case 'boot':{
        if(hostPath){try{const status=await api('host-repair/status',undefined,true);if(status.approved){repairToken=null;repairPending=false;}else{repairPending=true;const d=await ownerKeys.device();if(!d)throw Error('Khóa của yêu cầu ghép đã mất. PC cần tạo link mới.');await rememberRepairVault(status.vault);repairFingerprint=await repairCode(d.public_key,status.vault,status.request);}}catch(e){if(![403,404].includes(e.status))throw e;}}
        return JSON.stringify({room,has_link:!!credential,host_path:hostPath,repair:!!repairToken||repairPending,repair_pending:repairPending,repair_fingerprint:repairFingerprint});
      }
      case 'repair-request':{
        if(!hostPath||!repairToken||!repairAnchor)throw Error('Mở đầy đủ link ghép lại từ PC.');
        if(ownerKeys.store.persist)await ownerKeys.store.persist();const device=await ownerKeys.device(true);
        const pending=await api('host-repair/request',{token:repairToken,public_key:device.public_key},true);await rememberRepairVault(pending.vault);repairToken=null;repairPending=true;repairFingerprint=await repairCode(device.public_key,pending.vault,pending.request);
        result={repair_pending:true,repair_fingerprint:repairFingerprint};break;
      }
      case 'repair-status':{const status=await api('host-repair/status',undefined,true);if(status.approved){repairPending=false;ownerKeys.cachedStatus=null;select('main');}return JSON.stringify(status);}
      case 'repair-start':{
        let proof=data.proof.trim();if(proof.includes('#'))proof=new URLSearchParams(proof.split('#')[1]).get('key')||'';
        const device=await ownerKeys.device(true),status=await ownerKeys.status(true);
        const started=await api('owner/host-repair/start',{owner:proof,public_key:device.public_key},true);
        const anchor=status.vault?await C.fingerprint(status.vault.id+'|'+JSON.stringify([status.vault.check.v,status.vault.check.iv,status.vault.check.ciphertext])):'none';result={repair_link:location.origin+'/host/pair/'+messageId().slice(0,8)+'#repair='+started.token+'&vr='+anchor};break;
      }
      case 'repair-approve':{
        const pending=(await api('owner/host-repair',undefined,true)).pending;
        if(!pending?.candidate||pending.approved)throw Error('Không còn thiết bị chờ ghép');
        const current=await ownerKeys.status(true);if(data.code.replace(/\s+/g,'')!==await repairCode(pending.candidate.public_key,current.vault,pending.candidate.session))throw Error('Mã đối chiếu không khớp Host 2');
        const wrapped=await ownerKeys.replacement(pending.candidate.public_key);
        await api('owner/host-repair/approve',{session:pending.candidate.session,public_key:pending.candidate.public_key,...wrapped},true);break;
      }
      case 'repair-cancel':await api('owner/host-repair/cancel',{},true);break;
      case 'load':select(data.room||room);return JSON.stringify(await load());
      case 'login':{
        if(!credential)throw Error('Mở link mời riêng để vào phòng.');
        let reuse=false;if(hostPath){try{const current=await api('state',undefined,true);reuse=!!current.me.owner;}catch(e){if(e.status!==401)throw e;}}
        if(!reuse)await api('auth',hostPath?{owner:credential}:{invite:credential},hostPath);
        credential=null;break;
      }
      case 'send':await send(data.text||'');break;
      case 'availability':result=await api('owner/availability',{paused:!!data.paused},true);break;
      case 'choose-image':{
        const input=document.getElementById('picture');file=input.files[0]||null;input.value='';
        if(file&&file.size>Math.min(cached?.max_image||2097152,2097152)){file=null;throw Error('Chọn ảnh không quá 2 MB.');}
        result={filename:file?.name||''};break;
      }
      case 'remove-image':file=null;break;
      case 'invite':{
        const invite=await roomKeys.invitation(room,cached,api,data.slot,!!data.device,data.days);
        result={link:invite.link,until:fmt(invite.until),name:invite.name};break;
      }
      case 'create-room':{
        const status=await ownerKeys.status(true);if(!status.ready||!await ownerKeys.master(status))throw Error('Ghép hai thiết bị host trước khi tạo phòng E2EE.');
        const created=await api('rooms',{name:data.name,guests:data.guests,e2ee:true},true);select(created.id);result={room:room};
        try{await roomKeys.enable(room,api);}catch(e){e.createdRoom=room;throw e;}break;
      }
      case 'setup-keys':await ownerKeys.register();break;
      case 'pair':await ownerKeys.pair(data.session,data.code);break;
      case 'copy-fingerprint':await navigator.clipboard.writeText(await ownerKeys.ownFingerprint());break;
      case 'copy-invite':await navigator.clipboard.writeText(data.link);break;
      case 'enable-e2ee':await roomKeys.enable(room,api);signature='';break;
      case 'lock':await api('owner/lock',{slot:data.slot});break;
      case 'name':await api('owner/name',{slot:data.slot,name:data.name});break;
      case 'revoke':await api('revoke',{id:data.id},data.slot===0);break;
      case 'request-delete':await api('delete-request',{});break;
      case 'dismiss-request':await api('owner/dismiss-request',{});break;
      case 'logout':await api('logout',{});clearView();guestSecret=null;credential=null;break;
      case 'reset':case 'destroy':{
        let proof=data.proof.trim();if(proof.includes('#'))proof=new URLSearchParams(proof.split('#')[1]).get('key')||'';
        const encrypted=!!cached?.crypto?.required;
        await api('owner/'+action,{owner:proof,confirm:data.confirm});clearView();
        if(action==='destroy')select('main');
        else if(encrypted){try{await roomKeys.enable(room,api);}catch{result.warning='Đã reset. Mở phần khóa để khởi tạo lại E2EE trước khi gửi tin.';}}
        result.room=room;break;
      }
      default:throw Error('Thao tác không hợp lệ.');
    }
    return JSON.stringify(result);
  }catch(e){
    if((e.status===401||e.code==='instance_offline')&&action!=='login'){clearView();guestSecret=null;}
    throw JSON.stringify({status:e.status||0,message:e.message||'Không thực hiện được thao tác.',created_room:e.createdRoom||'',code:e.code||''});
  }
}

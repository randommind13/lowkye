import * as C from './e2ee.mjs';
const token=()=>C.encode64(C.randomSecret());
const context=(room,epoch,message,slot,part)=>({room,epoch,message,slot,part});
const ownerContext=(room,epoch)=>context(room,epoch,'owner-key',0,'room-key');
const guestContext=(room,epoch,slot,grant)=>context(room,epoch,grant,slot,'room-key');
const accessContext=(room,slot,grant)=>context(room,grant,'guest-access',slot,'access-key');
const checkContext=vault=>context('owner-vault',vault,'check',0,'vault-check');
const checkPin=check=>JSON.stringify([check.v,check.iv,check.ciphertext]);
export class BrowserKeyStore {
  async persist(){try{return await navigator.storage?.persist?.();}catch{return false;}}
  async db(){if(!this.opened)this.opened=new Promise((resolve,reject)=>{const r=indexedDB.open('lowkye-device-keys',1);r.onupgradeneeded=()=>r.result.createObjectStore('keys');r.onsuccess=()=>resolve(r.result);r.onerror=()=>reject(Error('Không mở được kho khóa thiết bị'));});return this.opened;}
  async get(name){const db=await this.db();return new Promise((resolve,reject)=>{const r=db.transaction('keys').objectStore('keys').get(name);r.onsuccess=()=>resolve(r.result);r.onerror=()=>reject(r.error);});}
  async put(name,value){const db=await this.db();return new Promise((resolve,reject)=>{const t=db.transaction('keys','readwrite');t.objectStore('keys').put(value,name);t.oncomplete=()=>resolve();t.onerror=()=>reject(t.error);});}
}
export class OwnerKeys {
  constructor(api,store=new BrowserKeyStore()){this.api=api;this.store=store;this.cachedStatus=null;this.lastStatus=0;this.masterKey=null;this.masterVersion='';}
  async device(create=false){let d=await this.store.get('host-device');if(!d&&create){d=await C.deviceKeyPair();await this.store.put('host-device',d);}return d;}
  async verifyVault(s){const pin=await this.store.get('trusted-owner-vault');if(pin&&(!s.vault||s.vault.id!==pin.id||checkPin(s.vault.check)!==pin.check))throw Error('Khóa host trên server đã thay đổi. Thiết bị từ chối tự nhận khóa khác.');return s;}
  async status(force=false){if(!force&&this.cachedStatus&&Date.now()-this.lastStatus<15000)return this.verifyVault(this.cachedStatus);const s=await this.api('status');await this.verifyVault(s);this.cachedStatus=s;this.lastStatus=Date.now();return s;}
  async register(){if(this.store.persist)await this.store.persist();const d=await this.device(true),s=await this.status(true);let payload={public_key:d.public_key};
    if(!s.vault){const raw=C.randomSecret(),id=token();try{const master=await C.importRoomKey(raw);payload={...payload,vault_id:id,wrapped_master:await C.wrapMaster(raw,d.public_key,id),check:await C.encryptBytes(master,new TextEncoder().encode('lowkye-owner-vault:'+id),checkContext(id))};}finally{raw.fill(0);}}
    const expected=s.vault?{id:s.vault.id,check:checkPin(s.vault.check)}:{id:payload.vault_id,check:checkPin(payload.check)};
    await this.store.put('trusted-owner-vault',expected);
    await this.api('register',payload);const result=await this.status(true);
    if(result.vault.id!==expected.id||checkPin(result.vault.check)!==expected.check)throw Error('Vault không khớp bước khởi tạo');
    if(payload.wrapped_master&&result.vault.devices[result.session]?.wrapped_master!==payload.wrapped_master)throw Error('Gói khóa thiết bị đã bị thay đổi');
    await this.store.put('trusted-owner-vault',expected);return result;
  }
  async master(status=null){const s=status||await this.status(),d=await this.device();await this.verifyVault(s);if(!s.vault||!d)return null;const entry=Object.values(s.vault.devices).find(x=>x.public_key===d.public_key);if(!entry?.wrapped_master)return null;
    const version=s.vault.id+':'+entry.wrapped_master;if(this.masterKey&&this.masterVersion===version)return this.masterKey;
    const raw=await C.unwrapMaster(entry.wrapped_master,d,s.vault.id);try{const key=await C.importRoomKey(raw);const check=await C.decryptBytes(key,s.vault.check,checkContext(s.vault.id));if(new TextDecoder().decode(check)!=='lowkye-owner-vault:'+s.vault.id)throw Error('Gói khóa host không khớp');this.masterKey=key;this.masterVersion=version;return key;}finally{raw.fill(0);}
  }
  async pair(session,confirmation){const s=await this.status(true),d=await this.device(),peer=s.vault?.devices[session];if(!peer||peer.wrapped_master||!d)throw Error('Thiết bị không còn chờ ghép');
    if(confirmation.replace(/\s+/g,'')!==await C.fingerprint(peer.public_key+'|'+s.vault.id+'|'+checkPin(s.vault.check)))throw Error('Mã đối chiếu không khớp thiết bị còn lại');
    await this.master(s);const self=Object.values(s.vault.devices).find(x=>x.public_key===d.public_key);if(!self?.wrapped_master)throw Error('Thiết bị này chưa giữ khóa');
    const raw=await C.unwrapMaster(self.wrapped_master,d,s.vault.id);try{const wrapped=await C.wrapMaster(raw,peer.public_key,s.vault.id);await this.api('pair',{session,public_key:peer.public_key,vault_id:s.vault.id,wrapped_master:wrapped});}finally{raw.fill(0);}return this.status(true);
  }
  async replacement(publicKey){const s=await this.status(true);if(!s.vault)return {};
    const d=await this.device();await this.master(s);const own=d&&Object.values(s.vault.devices).find(x=>x.public_key===d.public_key);if(!own?.wrapped_master)throw Error('PC không còn khóa để ghép lại Host 2');
    const raw=await C.unwrapMaster(own.wrapped_master,d,s.vault.id);try{return {vault_id:s.vault.id,wrapped_master:await C.wrapMaster(raw,publicKey,s.vault.id)};}finally{raw.fill(0);}
  }
  async ownFingerprint(){const d=await this.device(),pin=await this.store.get('trusted-owner-vault');return d&&pin?C.fingerprint(d.public_key+'|'+pin.id+'|'+pin.check):'';}
}
export class RoomKeys {
  constructor(owner,store=new BrowserKeyStore()){this.owner=owner;this.store=store;this.cache=new Map();}
  async saveGuest(room,grant,encoded){const raw=C.decode64(encoded,32);try{const key=await C.importRoomKey(raw);await this.store.put('guest:'+room+':'+grant,key);this.cache.clear();}finally{raw.fill(0);}}
  async key(room,state,epoch){const c=state.crypto,record=c?.keys?.[epoch];if(!record)throw Error('Thiếu khóa cho giai đoạn tin nhắn này');const identity=state.me.owner?'owner':state.me.grant;const cacheId=[room,epoch,identity,JSON.stringify(record)].join(':');if(this.cache.has(cacheId))return this.cache.get(cacheId);
    let raw;
    if(state.me.owner){const master=await this.owner.master();if(!master||!record.owner)throw Error('Thiết bị host chưa được ghép khóa');raw=await C.decryptBytes(master,record.owner,ownerContext(room,epoch));}
    else{const access=await this.store.get('guest:'+room+':'+state.me.grant);if(!access||!record.guest)throw Error('Thiết bị chưa nhận khóa từ link mời E2EE');raw=await C.decryptBytes(access,record.guest,guestContext(room,epoch,state.me.slot,state.me.grant));}
    try{const key=await C.importRoomKey(raw);this.cache.set(cacheId,key);return key;}finally{raw.fill(0);}
  }
  async enable(room,api){const s=await this.owner.status(true),master=await this.owner.master(s);if(!s.ready||!master)throw Error('Cần ghép khóa trên cả hai thiết bị host');const raw=C.randomSecret(),epoch=token();try{const owner=await C.encryptBytes(master,raw,ownerContext(room,epoch));await api('owner/e2ee/enable',{confirm:'ENABLE E2EE',vault_id:s.vault.id,epoch,owner});this.cache.clear();}finally{raw.fill(0);}}
  async accessRaw(room,state,slot){const m=state.members[slot],a=state.crypto.guest_access?.[slot],master=await this.owner.master();if(!master||!a||a.grant!==m.grant)throw Error('Cần cấp lại link E2EE cho guest '+slot);return C.decryptBytes(master,a.owner,accessContext(room,slot,m.grant));}
  async rekey(room,state,api,newAccess=null){const c=state.crypto,master=await this.owner.master();if(!master)throw Error('Thiết bị host chưa có khóa');const raws=new Map(),access={},guestKeys={};
    try{
      for(let slot=1;slot<state.members.length;slot++){const m=state.members[slot];if(m.until<=state.server_time)continue;let raw,a;
        if(newAccess?.slot===slot){raw=newAccess.raw.slice();a={grant:m.grant,owner:await C.encryptBytes(master,raw,accessContext(room,slot,m.grant))};}
        else{raw=await this.accessRaw(room,state,slot);a=c.guest_access[slot];}
        raws.set(slot,raw);access[slot]=a;guestKeys[slot]=await C.importRoomKey(raw);
      }
      const epoch=token(),newKey=C.randomSecret(),guests={},history={};
      try{
        const owner=await C.encryptBytes(master,newKey,ownerContext(room,epoch));
        for(const [slot,key]of Object.entries(guestKeys))guests[slot]={grant:state.members[slot].grant,key:await C.encryptBytes(key,newKey,guestContext(room,epoch,Number(slot),state.members[slot].grant))};
        for(const [oldId,record]of Object.entries(c.keys)){history[oldId]={};const old=await C.decryptBytes(master,record.owner,ownerContext(room,oldId));try{for(const [slot,key]of Object.entries(guestKeys))history[oldId][slot]={grant:state.members[slot].grant,key:await C.encryptBytes(key,old,guestContext(room,oldId,Number(slot),state.members[slot].grant))};}finally{old.fill(0);}}
        await api('owner/e2ee/rekey',{epoch,previous_epoch:c.current_epoch,membership:c.membership,owner,guest_access:access,guests,history});this.cache.clear();
      }finally{newKey.fill(0);}
    }finally{for(const raw of raws.values())raw.fill(0);}
  }
  async invitation(room,state,api,slot,device,days){if(!state.crypto?.enabled)return api('owner/invite',{slot,device,days});
    if(!await this.owner.master())throw Error('Cần ghép khóa host trước');
    const invite=await api('owner/invite',{slot,device,days,e2ee:true});let raw;
    try{const current=await api('state');if(device){raw=await this.accessRaw(room,current,slot);}else{raw=C.randomSecret();await this.rekey(room,current,api,{slot,raw});}return {...invite,link:invite.link+'&ek='+C.encode64(raw)};}finally{raw?.fill(0);}
  }
  clear(){this.cache.clear();}
}
export const messageContext=(room,epoch,message,slot,part)=>context(room,epoch,message,slot,part);
export const messageId=token;

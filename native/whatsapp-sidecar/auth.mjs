// Local encrypted single-writer auth store. No plaintext key files or auth logging.
import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto';
import { lstatSync, readFileSync, openSync, writeFileSync, fsyncSync, closeSync, renameSync, unlinkSync } from 'node:fs';
import { BufferJSON, initAuthCreds, proto } from 'baileys';
const MAX = 32 * 1024 * 1024;
const MAGIC = Buffer.from('VESWAB01');
const clean = value => typeof value === 'string' && value.length > 0 && value.length < 4096;
function regular(path) {
  let stat;
  try {stat=lstatSync(path);} catch(error){if(error?.code==='ENOENT')return false;throw error;}
  if (!stat.isFile() || stat.isSymbolicLink() || stat.size > MAX) throw new Error('invalid auth storage');
  return true;
}
export function encryptedAuth(path, key, binding) {
  if (!Buffer.isBuffer(key) || key.length !== 32 || !/^[a-f0-9]{64}$/.test(binding)) throw new Error('invalid auth key');
  const aad = Buffer.from(`vestra-whatsapp-beta-v1:${binding}`);
  let creds, records = new Map(), closed = false;
  const temp = `${path}.new`;
  if (regular(temp)) throw new Error('unfinished encrypted auth write');
  if (regular(path)) {
    const file = readFileSync(path);
    if (file.length < 36 || !file.subarray(0,8).equals(MAGIC)) throw new Error('invalid encrypted auth');
    const d = createDecipheriv('aes-256-gcm', key, file.subarray(8,20));
    d.setAAD(aad); d.setAuthTag(file.subarray(20,36));
    const parsed = JSON.parse(Buffer.concat([d.update(file.subarray(36)),d.final()]).toString('utf8'),BufferJSON.reviver);
    if (!parsed.creds || !Array.isArray(parsed.records)) throw new Error('invalid auth records');
    creds=parsed.creds; records=new Map(parsed.records.map(([type, items])=>[type,new Map(items)]));
  } else creds=initAuthCreds();
  function persist() {
    if (closed) throw new Error('auth closed');
    const plain=Buffer.from(JSON.stringify({creds,records:[...records].map(([type,values])=>[type,[...values]])},BufferJSON.replacer));
    if(plain.length>MAX-36) {plain.fill(0);throw new Error('auth storage limit');}
    const nonce=randomBytes(12), cipher=createCipheriv('aes-256-gcm',key,nonce);cipher.setAAD(aad);
    const encrypted=Buffer.concat([cipher.update(plain),cipher.final()]);plain.fill(0);
    const file=Buffer.concat([MAGIC,nonce,cipher.getAuthTag(),encrypted]);
    // One process owns this location. O_EXCL avoids following an existing temp alias.
    const fd=openSync(temp,'wx',0o600);
    try {writeFileSync(fd,file);fsyncSync(fd);} finally {closeSync(fd);}
    renameSync(temp,path);
  }
  const keys = {
    async get(type, ids) {
      const out=Object.create(null), items=records.get(type);
      for(const id of ids) if(clean(id) && items?.has(id)) {
        const value=items.get(id);
        out[id]=type==='app-state-sync-key' && value ? proto.Message.AppStateSyncKeyData.fromObject(value):value;
      }
      return out;
    },
    async set(data) {
      for(const [type, values] of Object.entries(data)) {
        if(!clean(type)) throw new Error('invalid auth record type');
        const items=records.get(type)??new Map();records.set(type,items);
        for(const [id,value] of Object.entries(values??{})) {
          if(!clean(id)) throw new Error('invalid auth record id');
          if(value==null)items.delete(id);else items.set(id,value);
        }
      }
      persist();
    },
    async clear(){records.clear();persist();},
    async *list(type){yield* records.get(type)??[];},
    async *listIds(type){yield* records.get(type)?.keys()??[];}
  };
  return {state:{creds,keys},persist,close(){closed=true;key.fill(0);records.clear();},erase(){closed=true;key.fill(0);records.clear();if(regular(path))unlinkSync(path);if(regular(temp))unlinkSync(temp);}};
}

// Private stdin/stdout only. No HTTP listener, remote control, arbitrary evaluation or logs.
import makeWASocket, { jidNormalizedUser, generateMessageIDV2 } from 'baileys';
import QRCode from 'qrcode';
import pino from 'pino';
import { createInterface } from 'node:readline';
import { pathToFileURL } from 'node:url';
import { encryptedAuth } from './auth.mjs';
const logger=pino({level:'silent'});
export const isJid = id => typeof id==='string' && /^[0-9]{5,20}@(s\.whatsapp\.net|lid)$/.test(id);
const phone = id => isJid(id) && id.endsWith('@s.whatsapp.net');
export const reconnect = ({statusCode,attempt,initiatedBy}) => {
  if(initiatedBy==='local' || ![408,428,503,515].includes(statusCode) || attempt>8)return false;
  return Math.min(30_000,1000*2**Math.max(0,attempt-1));
};
export class Wire {
  mode; account; connected=false; allowed=new Set(); sent=new Set(); seen=new Set(); startAt=0; sendTimes=[];
  constructor(mode){if(!['self_chat','dedicated'].includes(mode))throw new Error('mode');this.mode=mode;}
  bind(account, now=Date.now()) {if(!isJid(account) || this.account&&account!==this.account)throw new Error('identity changed');this.account=account;this.connected=true;this.startAt=Math.floor(now/1000);}
  authorizes(jid){return this.connected && isJid(jid) && (this.mode==='self_chat'?jid===this.account:this.allowed.has(jid));}
  async incoming(key, body, stamp, kind, map=async()=>null){
    if(!this.connected || kind!=='notify' || !key || !isJid(jidNormalizedUser(key.remoteJid)) || key.participant || typeof key.id!=='string' || key.id.length>128 || this.sent.has(key.id) || !Number.isFinite(stamp) || stamp<this.startAt || stamp>Math.floor(Date.now()/1000)+30)return null;
    let remote=jidNormalizedUser(key.remoteJid);
    // Never guess a LID from digits. Only the actual library-authenticated matching mapping may
    // bind a LID to the owner's explicitly verified PN. Missing/mismatching mapping => no reply.
    if(remote.endsWith('@lid') && phone(key.remoteJidAlt)){
      const pn=await map(remote); if(pn===key.remoteJidAlt) remote=pn;
    }
    if(!this.authorizes(remote) || this.mode==='self_chat'&&!key.fromMe || this.mode==='dedicated'&&key.fromMe)return null;
    const text=body?.conversation ?? body?.extendedTextMessage?.text;
    if(typeof text!=='string' || !text.trim() || Buffer.byteLength(text)>8192 || this.seen.size>=20_000)return null;
    const seen=`${remote}\0${key.id}`;if(this.seen.has(seen))return null;this.seen.add(seen);
    return {type:'message',message:{sender:remote,chat:remote,id:key.id,from_me:!!key.fromMe,live:true,echo:false,text}};
  }
  grant(jid){if(this.mode!=='dedicated'||!phone(jid)||jid===this.account||this.allowed.size>=32)throw new Error('grant');this.allowed.add(jid);}
  revoke(jid){this.allowed.delete(jid);}
  reserve(now=performance.now()) {
    this.sendTimes=this.sendTimes.filter(at=>now-at<60_000);
    if(this.sendTimes.length>=20 || this.sendTimes.length&&now-this.sendTimes.at(-1)<3000)return false;
    this.sendTimes.push(now);return true;
  }
  output(jid,kind,content){
    if(!this.connected || !isJid(jid) || typeof content!=='string' || !content.trim() || Buffer.byteLength(content)>8192)return false;
    if(kind==='challenge')return this.mode==='dedicated' && phone(jid) && jid!==this.account && !this.allowed.has(jid) && /^Vestra verification code: [0-9]{6}$/.test(content);
    return kind==='reply'&&this.authorizes(jid);
  }
}
let sock,auth,wire,closed=false,started=false,qrSerial=0;
const emit = obj => process.stdout.write(`${JSON.stringify(obj)}\n`);
const fatal = () => {if(closed)return;closed=true;wire && (wire.connected=false);auth?.close();emit({type:'fatal'});process.exitCode=1;setTimeout(()=>process.exit(1),20).unref();};
async function stop(logout=false){
  if(closed)return;closed=true;if(wire)wire.connected=false;
  let remote=false;
  try{if(logout && sock){await Promise.race([sock.logout(),new Promise((_,reject)=>setTimeout(()=>reject(new Error('timeout')),5000))]);remote=true;}else await sock?.end(undefined);}catch{}
  try{if(logout)auth?.erase();else auth?.close();}catch{remote=false;}
  emit({type:logout?'logged_out':'stopped',remote});process.exit(0);
}
function terminal(loggedOut=false){
  if(closed)return;
  wire && (wire.connected=false);
  try {if(loggedOut)auth?.erase();else auth?.close();}catch{fatal();return;}
  closed=true;emit({type:'terminal',logged_out:loggedOut});process.exit(0);
}
async function start(msg){
  if(started || typeof msg.path!=='string' || typeof msg.key!=='string' || typeof msg.binding!=='string')throw new Error('start');
  started=true;wire=new Wire(msg.mode);
  auth=encryptedAuth(msg.path,Buffer.from(msg.key,'base64'),msg.binding);msg.key='';
  // Ignore contacts/history/media; no getMessage cache or link previews. Actual pair only after
  // the owner clicks Pair in native Settings. No test invokes this function with a real socket.
  sock=makeWASocket({auth:auth.state,autoConnect:false,logger,browser:['Vestra','Desktop','1.0'],syncFullHistory:false,
    shouldSyncHistoryMessage:()=>false,markOnlineOnConnect:false,emitOwnEvents:false,enableRecentMessageCache:false,
    generateHighQualityLinkPreview:false,getMessage:async()=>undefined,
    shouldIgnoreJid:id=>!isJid(jidNormalizedUser(id)),reconnect:ctx=>{const delay=reconnect(ctx);if(delay===false&&ctx.initiatedBy!=='local')queueMicrotask(()=>terminal([401,516].includes(ctx.statusCode)));return delay;}});
  sock.ev.on('creds.update',()=>{try{if(!closed)auth.persist();}catch{fatal();}});
  sock.ev.on('connection.update',async up=>{
    if(closed)return;
    try{
      if(up.qr){wire.connected=false;const request=++qrSerial;const png=await QRCode.toBuffer(up.qr,{type:'png',width:320,margin:4,errorCorrectionLevel:'M'});if(!closed&&!wire.connected&&request===qrSerial)emit({type:'qr',png:png.toString('base64')});}
      if(up.connection==='open'){qrSerial++;wire.bind(jidNormalizedUser(sock.user?.id));emit({type:'connected',account:wire.account});}
      if(up.connection==='close'){
        qrSerial++;wire.connected=false;const code=up.lastDisconnect?.error?.output?.statusCode;
        if([401,440,403,411,500,516].includes(code)) {terminal([401,516].includes(code));return;}
        emit({type:'disconnected'});
      }
    }catch{fatal();}
  });
  sock.ev.on('messages.upsert',async ({messages,type})=>{
    try{for(const m of messages){if(closed)break;const event=await wire.incoming(m.key,m.message,Number(m.messageTimestamp),type,id=>sock.signalRepository.lidMapping.getPNForLID(id));if(event&&!closed)emit(event);}}catch{fatal();}
  });
  await sock.connect();
}
async function command(msg){
  if(closed)return;
  switch(msg.type){
    case 'start': start(msg).catch(fatal);return;
    case 'stop': return stop(false);
    case 'logout': return stop(true);
    case 'grant': wire.grant(msg.jid);return;
    case 'revoke': wire.revoke(msg.jid);return;
    case 'send': {
      if(!wire?.output(msg.jid,msg.kind,msg.text)||wire.sent.size>=20_000||!wire.reserve())throw new Error('output');
      const id=generateMessageIDV2(sock.user?.id);wire.sent.add(id);
      await sock.sendMessage(msg.jid,{text:msg.text},{messageId:id});return;
    }
    default: throw new Error('unknown command');
  }
}
if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) {
  const input=createInterface({input:process.stdin,crlfDelay:Infinity,terminal:false});
  let pending=Promise.resolve();
  input.on('line',line=>{if(line.length>32_768){fatal();return;}pending=pending.then(()=>command(JSON.parse(line))).catch(fatal);});
  input.on('close',()=>{closed=true;auth?.close();process.exit(0);});
  process.on('uncaughtException',fatal);process.on('unhandledRejection',fatal);
}

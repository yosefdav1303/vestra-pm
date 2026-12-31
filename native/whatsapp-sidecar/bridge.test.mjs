import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {Wire,reconnect,dispatcher} from './bridge.mjs';
import {encryptedAuth} from './auth.mjs';
const A='62000000001@s.whatsapp.net', B='62000000002@s.whatsapp.net', C='62000000003@s.whatsapp.net';
const now=()=>Math.floor(Date.now()/1000);
const key=(remoteJid,id='id1',fromMe=false)=>({remoteJid,id,fromMe});
const body={conversation:'synthetic prompt'};

test('self chat only, no echo, offline append, group, or duplicate',async()=>{
  const w=new Wire('self_chat');w.bind(A);
  const receive=(k,type='notify',stamp=now())=>w.incoming(k,body,stamp,type);
  assert.equal(await receive(key(B,'other',true)),null);
  assert.equal(await receive(key('62000000001@g.us','group',true)),null);
  assert.equal(await receive(key(A,'history',true),'append'),null);
  assert.equal(await receive(key(A,'old',true),'notify',now()-100),null);
  assert.equal(await receive(key(A,'notself',false)),null);
  w.sent.add('our-echo');assert.equal(await receive(key(A,'our-echo',true)),null);
  const direct=await receive(key(A,'own',true));assert.equal(direct.message.sender,A);assert.equal(direct.message.forwarded,false);
  assert.equal(await receive(key(A,'own',true)),null);
  assert.equal(w.output(B,'reply','not allowed'),false);
  assert.equal(w.output(A,'reply','reply'),true);
  assert.equal(w.output(B,'challenge','Vestra verification code: 123456'),false);
});
test('dedicated grants and revocation, only authenticated matching LID mapping',async()=>{
  const w=new Wire('dedicated');w.bind(A);w.grant(B);
  assert.equal(await w.incoming(key(C),body,now(),'notify'),null);
  assert.equal(w.output(C,'reply','no'),false);
  assert.equal(w.output(C,'challenge','Vestra verification code: 123456'),true);
  assert.equal(w.output(C,'challenge','wrong'),false);
  assert.equal(w.output('62000000002@g.us','challenge','Vestra verification code: 123456'),false);
  const lid={remoteJid:'12345678901@lid',remoteJidAlt:B,id:'mapped',fromMe:false};
  assert.equal(await w.incoming(lid,body,now(),'notify',async()=>C),null);
  assert.equal((await w.incoming(lid,body,now(),'notify',async()=>B)).message.sender,B);
  assert.equal(await w.incoming(key(B,'fromMe',true),body,now(),'notify'),null);
  assert.equal(await w.incoming(key(B,'media'),{imageMessage:{caption:'secret'}},now(),'notify'),null);
  const forwarded=await w.incoming(key(B,'forwarded'),{extendedTextMessage:{text:'/task SYNTHETIC_FORWARDED_COMMAND',contextInfo:{isForwarded:true,forwardingScore:1}}},now(),'notify');assert.equal(forwarded.message.forwarded,true);
  const scoreOnly=await w.incoming(key(B,'score'),{extendedTextMessage:{text:'/tasks',contextInfo:{forwardingScore:2}}},now(),'notify');assert.equal(scoreOnly.message.forwarded,true);
  w.revoke(B);assert.equal(w.output(B,'reply','no'),false);assert.equal(await w.incoming(key(B,'revoked'),body,now(),'notify'),null);
  assert.throws(()=>w.bind(C));
});
test('queued transport reply is revoked immediately and cannot revive after regrant',async()=>{
  const w=new Wire('dedicated');w.bind(A);w.grant(B);let unblock;const held=new Promise(r=>unblock=r);const sent=[];
  const dispatch=dispatcher(async(msg,ticket)=>{
    if(msg.type==='revoke'){w.revoke(msg.jid);return;}
    if(msg.type==='grant'){w.grant(msg.jid);return;}
    if(msg.type==='stop'){w.connected=false;return;}
    if(ticket&&w.ticket(msg)===ticket){sent.push(msg.text);if(msg.text==='already initiated')await held;}
  },msg=>w.ticket(msg),e=>{throw e;});
  const first=dispatch({type:'send',kind:'reply',jid:B,text:'already initiated'});await Promise.resolve();assert.deepEqual(sent,['already initiated']);
  const stale=dispatch({type:'send',kind:'reply',jid:B,text:'stale reply'});
  await dispatch({type:'revoke',jid:B});assert.equal(w.authorizes(B),false);await dispatch({type:'grant',jid:B});
  const after=dispatch({type:'send',kind:'reply',jid:B,text:'after regrant'});
  unblock();await Promise.all([first,stale,after]);assert.deepEqual(sent,['already initiated','after regrant']);
});
test('stop invalidates pending unsent transport frame immediately',async()=>{
  const w=new Wire('dedicated');w.bind(A);w.grant(B);let unblock;const held=new Promise(r=>unblock=r);const sent=[];
  const dispatch=dispatcher(async(msg,ticket)=>{if(msg.type==='stop'){w.connected=false;return;}if(ticket&&w.ticket(msg)===ticket){sent.push(msg.text);await held;}},msg=>w.ticket(msg),e=>{throw e;});
  const first=dispatch({type:'send',kind:'reply',jid:B,text:'initiated'});await Promise.resolve();assert.deepEqual(sent,['initiated']);
  const pending=dispatch({type:'send',kind:'reply',jid:B,text:'unsent'});await dispatch({type:'stop'});assert.equal(w.authorizes(B),false);unblock();await Promise.all([first,pending]);assert.deepEqual(sent,['initiated']);
});
test('global actual send rate' ,()=>{const w=new Wire('dedicated');for(let i=0;i<20;i++){assert.equal(w.reserve(i*3000),true);assert.equal(w.reserve(i*3000+2999),false);}assert.equal(w.reserve(59999),false);assert.equal(w.reserve(60000),true);});
test('hard stop on logout, conflict, forbidden; bounded retry for transient',()=>{
  for(const statusCode of [401,440,403,411,500,516,undefined])assert.equal(reconnect({statusCode,attempt:1}),false);
  assert.equal(reconnect({statusCode:408,attempt:1}),1000);assert.equal(reconnect({statusCode:408,attempt:2}),2000);assert.equal(reconnect({statusCode:408,attempt:8}),30000);
  assert.equal(reconnect({statusCode:408,attempt:9}),false);
});
test('encrypted auth roundtrip, tamper/binding/wrong key refusal, no plaintext or extra file',async()=>{
  const root=mkdtempSync(join(tmpdir(),'vestra-whatsapp-fixture-')), path=join(root,'auth.enc');
  try {
    const binding='a'.repeat(64), key=()=>Buffer.alloc(32,17);
    const first=encryptedAuth(path,key(),binding);first.state.creds.syntheticMarker='ONLY_SYNTHETIC_SECRET';
    await first.state.keys.set({'session':{'fixture-id':Buffer.from('SYNTHETIC_SIGNAL_KEY')}});first.persist();first.close();
    const file=readFileSync(path);assert.equal(file.subarray(0,8).toString(),'VESWAB01');assert.equal(file.includes(Buffer.from('ONLY_SYNTHETIC_SECRET')),false);assert.equal(file.includes(Buffer.from('SYNTHETIC_SIGNAL_KEY')),false);
    assert.throws(()=>encryptedAuth(path,Buffer.alloc(32,18),binding));assert.throws(()=>encryptedAuth(path,key(),'b'.repeat(64)));
    const second=encryptedAuth(path,key(),binding);assert.equal(second.state.creds.syntheticMarker,'ONLY_SYNTHETIC_SECRET');assert.equal(Buffer.from((await second.state.keys.get('session',['fixture-id']))['fixture-id']).toString(),'SYNTHETIC_SIGNAL_KEY');second.close();
    const corrupt=Buffer.from(file);corrupt[corrupt.length-1]^=1;writeFileSync(path,corrupt);assert.throws(()=>encryptedAuth(path,key(),binding));
    writeFileSync(path,file);const third=encryptedAuth(path,key(),binding);third.erase();assert.throws(()=>readFileSync(path));
  }finally{rmSync(root,{recursive:true,force:true});}
});

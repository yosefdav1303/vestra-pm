// CI-only synthetic bridge. Never staged or packaged. No network import or real counterpart.
import {createInterface} from 'node:readline';
import {appendFileSync,existsSync,readFileSync,unlinkSync} from 'node:fs';
import {dirname,join,basename} from 'node:path';
const emit=x=>process.stdout.write(JSON.stringify(x)+'\n');
const account='62000000001@s.whatsapp.net';
let timer=null,log=null,signal=null;
for await(const line of createInterface({input:process.stdin,terminal:false})){
  const msg=JSON.parse(line);
  if(msg.type==='start'){
    const dir=dirname(msg.path),root=dirname(dir);
    if(basename(dir)!=='.vestra'||!basename(root).startsWith('vestra-wa-owner-')||!existsSync(join(dir,'synthetic-owner-uat.ok'))||msg.mode!=='self_chat')throw Error('not isolated owner UAT');
    // Do not persist, inspect or log the generated local credential key.
    delete msg.key;
    signal=join(dir,'synthetic-owner-incoming.json');log=join(dir,'synthetic-owner-outbound.jsonl');
    emit({type:'connected',account});
    timer=setInterval(()=>{
      if(!existsSync(signal))return;
      let message;try{message=JSON.parse(readFileSync(signal,'utf8'));unlinkSync(signal);}catch{return;}
      if(typeof message.id!=='string'||typeof message.text!=='string')throw Error('bad synthetic message');
      emit({type:'message',message:{sender:account,chat:account,id:message.id,text:message.text,live:true,echo:false,forwarded:false,from_me:true}});
    },100);
  }else if(msg.type==='send'&&log){appendFileSync(log,JSON.stringify({type:msg.type,kind:msg.kind,jid:msg.jid,text:msg.text})+'\n');}
  else if(msg.type==='logout'){emit({type:'logged_out',remote:false});break;}
  else if(msg.type==='stop')break;
  else throw Error('unsupported synthetic fixture operation');
}
if(timer)clearInterval(timer);

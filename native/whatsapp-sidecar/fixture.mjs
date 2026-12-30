// Test-only private-pipe fixture. No network, no Baileys pairing, no real user data.
import {createInterface} from 'node:readline';
import {appendFileSync} from 'node:fs';
const log=process.argv[2];let lostLogout=false;
const emit=x=>process.stdout.write(JSON.stringify(x)+'\n');
for await(const line of createInterface({input:process.stdin,terminal:false})){const msg=JSON.parse(line);
  if(msg.type==='start')emit({type:'connected',account:'62000000001@s.whatsapp.net'});
  else if(msg.type==='fixture_message')emit({type:'message',message:msg.message});
  else if(msg.type==='fixture_disconnect')emit({type:'disconnected'});
  else if(msg.type==='fixture_terminal')emit({type:'terminal',logged_out:false});
  else if(msg.type==='fixture_lost_logout'){lostLogout=true;appendFileSync(log,JSON.stringify({type:'fixture_lost_logout'})+'\n');}
  else if(msg.type==='logout'){if(lostLogout)process.exit(0);emit({type:'logged_out',remote:true});break;}
  else if(msg.type==='stop')break;
  else if(['send','grant','revoke'].includes(msg.type))appendFileSync(log,JSON.stringify(msg)+'\n');
  else {emit({type:'fatal'});break;}
}

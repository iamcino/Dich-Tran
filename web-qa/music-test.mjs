// Real approved MP3 bytes + deterministic media-element API shim. This
// proves playlist controls, scene switching, and independence, not physical speaker quality.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {MusicDesk} from './dist/audio.js';
const assets=[
  ['so-ha-han-gioi.mp3','28112b12aab79507bb4e707262bc7bc81b78f64c1b08c315314fb76582f87a09'],
  ['khai-cuoc.mp3','56eff33d14800e730cb7205b4576ab34918650cc01f12cfe4518d0d45d5b38be'],
  ['tan-cuoc-tinh-tam.mp3','79a5c739b2a8cb3956c5ecc8847fccc345846fc9e7195df549f0e13869554677'],
  ['co-up-cao-trao.mp3','d6455569fdc167fa6d51cfb22a6ec4061d0362f8de80a18f012edb593385e28a'],
  ['truc-van.mp3','421efc24482039b5159fc6e186d97eef99e6074cdb1fc6fdca4a3042ed8d4880'],
  ['tinh-an.mp3','b00fba8621319465fd49150c1d85d999dd8d0058b02144b0be237a7867c2c095'],
];
for(const [file,sha] of assets)assert.equal(createHash('sha256').update(readFileSync(new URL('./dist/music/'+file,import.meta.url))).digest('hex'),sha);
let played=0;
globalThis.Audio=class{
 constructor(src){this.src=src;this.paused=true;this.events={};}
 addEventListener(name,cb){this.events[name]=cb;}
 async play(){this.paused=false;played++;}
 pause(){this.paused=true;}
};
const prefs={musicEnabled:true,musicVolume:35,cueVolume:70,voiceVolume:65};
let saves=0;
const status={},desk=new MusicDesk(prefs,()=>saves++,status);
assert.equal(played,0);assert.equal(saves,0);desk.setScene('lobby');assert.equal(saves,0);assert.equal(prefs.musicTrack,undefined);
desk.unlock();await Promise.resolve();assert.equal(played,1);assert.match(desk.audio.src,/khai-cuoc.mp3$/);assert.equal(desk.audio.volume,.35);
prefs.musicVolume=50;desk.volume();assert.equal(desk.audio.volume,.5);assert.equal(prefs.cueVolume,70);assert.equal(prefs.voiceVolume,65);
desk.audio.events.ended();await Promise.resolve();assert.match(desk.audio.src,/tan-cuoc-tinh-tam.mp3$/);assert.equal(saves,0);assert.equal(prefs.musicTrack,undefined);
desk.enable(false);assert.equal(desk.audio.paused,true);assert.equal(saves,1);
for(let i=0;i<assets.length;i++)desk.next();
assert.equal(prefs.musicTrack,'tan-cuoc-tinh-tam.mp3');assert.equal(played,2);assert.equal(saves,7);desk.enable(true);await Promise.resolve();assert.equal(played,3);
// Subsequent scenes and auto-next remain transient; a manual next stays in
// the same scene and persists a filename that restores on a fresh session.
desk.setScene('co_up');await Promise.resolve();assert.match(desk.audio.src,/co-up-cao-trao.mp3$/);assert.equal(saves,8);
desk.next();await Promise.resolve();assert.match(desk.audio.src,/truc-van.mp3$/);assert.equal(prefs.musicTrack,'truc-van.mp3');assert.equal(saves,9);
desk.setScene('co_up');await Promise.resolve();assert.match(desk.audio.src,/truc-van.mp3$/);
desk.setScene('puzzle');await Promise.resolve();assert.match(desk.audio.src,/tan-cuoc-tinh-tam.mp3$/);
desk.setScene('battle');await Promise.resolve();assert.match(desk.audio.src,/so-ha-han-gioi.mp3$/);assert.equal(prefs.musicTrack,'truc-van.mp3');assert.equal(saves,9);
for(const [saved,expected] of [[0,'truc-van.mp3'],[1,'tinh-an.mp3'],['co-up-cao-trao.mp3','co-up-cao-trao.mp3']]){
 const restored={musicEnabled:true,musicTrack:saved,musicVolume:35};let writes=0;
 const reloaded=new MusicDesk(restored,()=>writes++,{});reloaded.setScene('lobby');reloaded.unlock();await Promise.resolve();
 assert.ok(reloaded.audio.src.endsWith(expected));assert.equal(restored.musicTrack,saved);assert.equal(writes,0);
}
console.log('PASS: exact six approved MP3s, legacy/stable track choice, transient scene and auto-next, gesture gate, independent volume, manual persistence');

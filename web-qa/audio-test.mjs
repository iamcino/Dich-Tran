// Real WASM PCM and the actual Web Audio mixer; only the output device is shimmed.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {WASI} from 'node:wasi';
import {SoundDesk} from './dist/audio.js';
const wasi=new WASI({version:'preview1',args:[],env:{},preopens:{}});
const instance=new WebAssembly.Instance(new WebAssembly.Module(readFileSync(new URL('./dist/engine.wasm',import.meta.url))),wasi.getImportObject());
wasi.initialize(instance);const e=instance.exports;
const started=[];let stopped=0;
class FakeAudio{
 constructor(){this.state='running';this.currentTime=0;this.destination={}}
 resume(){return Promise.resolve()}
 createBuffer(channels,n,rate){const data=new Float32Array(n);return {rate,n,data,getChannelData:()=>data}}
 createGain(){return {gain:{value:0},connect(){return this}}}
 createBufferSource(){return {buffer:null,gain:null,connect(g){this.gain=g;return g},start(time){started.push({buffer:this.buffer,time,volume:this.gain.gain.value})},stop(){stopped++}}}
}
globalThis.AudioContext=FakeAudio;
const prefs={board:0,piece:0,cueVolume:30,voiceVolume:70,voiceEnabled:true};
const sound=new SoundDesk(e,prefs,()=>{},{});
sound.unlock();
sound.committed({check:false,captured:false,identity:'move1'});assert.equal(started.length,1);
sound.committed({check:true,captured:false,identity:'move2'});assert.equal(started.length,3);
assert.equal(started[1].volume,.3);assert.equal(started[2].volume,.7);assert.equal(started[2].time,.05);
assert.equal(started[2].buffer.rate,48000);assert.ok(started[2].buffer.data.some(v=>Math.abs(v)>.1));
sound.committed({check:true,captured:false,identity:'move2'});assert.equal(started.length,4); // repeated receipt cannot re-xướng
prefs.cueVolume=0;sound.committed({check:true,captured:false,identity:'move3'});assert.equal(started.length,5);assert.equal(started[4].volume,.7);
prefs.voiceEnabled=false;sound.committed({check:true,captured:false,identity:'move4'});assert.equal(started.length,5);
sound.reset();assert.ok(stopped>=1);
console.log('PASS: real bundled Vietnamese PCM, receipt identity, independent volume and stop');

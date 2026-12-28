// Shared Rust material PCM and bundled Vietnamese announcement, never network TTS.
export class SoundDesk {
  constructor(engine,prefs,save,status){
    this.e=engine;this.prefs=prefs;this.save=save;this.status=status;this.context=null;this.cache=new Map();
    this.lastCheck=null;this.voiceNode=null;
    if(status)status.textContent="Lời xướng tiếng Việt có sẵn. Chạm bàn hoặc nút để mở âm thanh.";
  }
  unlock(){
    if(this.context){if(this.context.state==="suspended")void this.context.resume().catch(()=>{});return;}
    const Audio=globalThis.AudioContext||globalThis.webkitAudioContext;
    if(!Audio)return;
    try{this.context=new Audio();void this.context.resume().catch(()=>{});}catch{}
  }
  decode(key,p,len){
    let buffer=this.cache.get(key);if(buffer)return buffer;
    if(!p||len<46)return null;
    const data=new DataView(this.e.memory.buffer,p,len);
    const rate=data.getUint32(24,true),channels=data.getUint16(22,true),bytes=data.getUint32(40,true);
    if(channels!==1||bytes>len-44||data.getUint16(34,true)!==16)return null;
    buffer=this.context.createBuffer(1,bytes/2,rate);const out=buffer.getChannelData(0);
    for(let n=0;n<out.length;n++)out[n]=data.getInt16(44+n*2,true)/32768;
    this.cache.set(key,buffer);return buffer;
  }
  play(buffer,volume,delay=0){
    if(!buffer||!volume)return null;
    const node=this.context.createBufferSource(),gain=this.context.createGain();
    node.buffer=buffer;gain.gain.value=Math.max(0,Math.min(1,volume/100));
    node.connect(gain).connect(this.context.destination);node.start(this.context.currentTime+delay);
    return node;
  }
  cue(kind){
    if(!this.context||this.context.state!=="running"||!this.e.dt_cue_render||!this.prefs.cueVolume)return;
    const key=[kind,this.prefs.board,this.prefs.piece].join("/");
    try {
      let buffer=this.cache.get(key);
      if(!buffer){const p=this.e.dt_cue_render(kind,this.prefs.board,this.prefs.piece);buffer=this.decode(key,p,this.e.dt_cue_bytes());}
      this.play(buffer,this.prefs.cueVolume);
    }catch{}
  }
  stopVoice(){try{this.voiceNode?.stop();}catch{}this.voiceNode=null;}
  reset(){this.lastCheck=null;this.stopVoice();}
  committed({check,captured,identity}){
    this.cue(check?4:captured?3:2);
    if(!check||!this.prefs.voiceEnabled||this.lastCheck===identity||!this.prefs.voiceVolume||!this.context||this.context.state!=="running")return;
    // Only a confirmed move is allowed to play voice. Theme/review never call this.
    this.lastCheck=identity;
    try{
      this.stopVoice();
      const buffer=this.decode("check-vi",this.e.dt_voice_check(),this.e.dt_voice_bytes());
      this.voiceNode=this.play(buffer,this.prefs.voiceVolume,.05);
    }catch{}
  }
}

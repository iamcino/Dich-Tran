// Cino material PCM comes from the shared Rust cue, not browser oscillator.
export class SoundDesk {
  constructor(engine, prefs, save, status) {
    this.e=engine;this.prefs=prefs;this.save=save;this.status=status;this.context=null;this.cache=new Map();
    this.lastCheck=null;this.voice=null;
    if(typeof speechSynthesis!=="undefined"){
      const refresh=()=>{const voices=speechSynthesis.getVoices().filter(v=>v.localService && /^vi(?:-|$)/i.test(v.lang));this.voice=voices.find(v=>/nam|male/i.test(v.name))||voices.find(v=>v.localService)||null;this.voiceMessage();};
      refresh();speechSynthesis.addEventListener?.("voiceschanged",refresh);
    }else this.voiceMessage();
  }
  voiceMessage(){
    if(this.status)this.status.textContent=this.voice?"Giọng tiếng Việt của thiết bị sẵn sàng.":"Chưa có giọng tiếng Việt trên thiết bị; vẫn báo chiếu bằng chữ.";
  }
  unlock(){
    if(this.context){if(this.context.state==="suspended")void this.context.resume().catch(()=>{});return;}
    const Audio=globalThis.AudioContext||globalThis.webkitAudioContext;
    if(!Audio)return;
    try{this.context=new Audio();void this.context.resume().catch(()=>{});}catch{}
  }
  cue(kind){
    if(!this.context||this.context.state!=="running"||!this.e.dt_cue_render||!this.prefs.cueVolume)return;
    const key=[kind,this.prefs.board,this.prefs.piece].join("/");
    try {
      let buffer=this.cache.get(key);
      if(!buffer){
        const p=this.e.dt_cue_render(kind,this.prefs.board,this.prefs.piece),len=this.e.dt_cue_bytes();
        if(!p||len<46)return;
        // Copy the actual RIFF PCM while the WASM memory is borrowed.
        const data=new DataView(this.e.memory.buffer,p,len);
        const rate=data.getUint32(24,true),channels=data.getUint16(22,true),bytes=data.getUint32(40,true);
        if(channels!==1||bytes>len-44||data.getUint16(34,true)!==16)return;
        buffer=this.context.createBuffer(1,bytes/2,rate);
        const out=buffer.getChannelData(0);
        for(let n=0;n<out.length;n++)out[n]=data.getInt16(44+n*2,true)/32768;
        this.cache.set(key,buffer);
      }
      const node=this.context.createBufferSource(),gain=this.context.createGain();
      node.buffer=buffer;gain.gain.value=Math.max(0,Math.min(1,this.prefs.cueVolume/100));
      node.connect(gain).connect(this.context.destination);node.start();
    }catch{}
  }
  reset(){this.lastCheck=null; if(typeof speechSynthesis!=="undefined")speechSynthesis.cancel();}
  committed({check,captured,identity}){
    this.cue(check?4:captured?3:2);
    if(!check||!this.prefs.voiceEnabled||!this.voice||this.lastCheck===identity||this.prefs.voiceVolume<=0)return;
    // A move receipt is the ONLY trigger. Render, review, resize and theme
    // changes never replay a spoken check.
    this.lastCheck=identity;
    try {
      const phrase=new SpeechSynthesisUtterance("Chiếu tướng!");
      phrase.lang="vi-VN";phrase.voice=this.voice;phrase.rate=.86;phrase.pitch=.95;phrase.volume=this.prefs.voiceVolume/100;
      speechSynthesis.cancel();speechSynthesis.speak(phrase);
    }catch{}
  }
}

// Shared Rust material PCM, event SFX, and bundled Vietnamese announcement, never network TTS.
export class SoundDesk {
  constructor(engine,prefs,save,status,musicStatus){
    this.e=engine;this.prefs=prefs;this.save=save;this.status=status;this.context=null;this.cache=new Map();
    this.lastCheck=null;this.voiceNode=null;this.music=new MusicDesk(prefs,save,musicStatus);
    if(status)status.textContent="Lời xướng tiếng Việt có sẵn. Chạm bàn hoặc nút để mở âm thanh.";
  }
  unlock(){
    this.music.unlock();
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
    if((channels!==1&&channels!==2)||bytes>len-44||data.getUint16(34,true)!==16)return null;
    const frames=Math.floor(bytes/(2*channels));
    buffer=this.context.createBuffer(channels,frames,rate);
    for(let ch=0;ch<channels;ch++){
      const out=buffer.getChannelData(ch);
      for(let n=0;n<frames;n++)out[n]=data.getInt16(44+(n*channels+ch)*2,true)/32768;
    }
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
  sfx(kind){
    if(!this.context||this.context.state!=="running"||!this.e.dt_sfx_ptr||!this.prefs.cueVolume)return;
    const key="sfx/"+kind;
    try {
      let buffer=this.cache.get(key);
      if(!buffer){buffer=this.decode(key,this.e.dt_sfx_ptr(kind),this.e.dt_sfx_bytes(kind));}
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

// Music is a separate media element, never a voice/cue node. It continues
// across moves, follows the active scene (battle/lobby/puzzle/co_up) while
// preserving manual next() overrides within a scene, and starts only after a
// browser gesture.
export class MusicDesk {
  static tracks=[
    ["Sở Hà Hán Giới","so-ha-han-gioi.mp3"],
    ["Khai Cuộc","khai-cuoc.mp3"],
    ["Tàn Cuộc Tĩnh Tâm","tan-cuoc-tinh-tam.mp3"],
    ["Cờ Úp Cao Trào","co-up-cao-trao.mp3"],
    ["Trúc Vân","truc-van.mp3"],
    ["Tĩnh Án","tinh-an.mp3"],
  ];
  static scenes={battle:0,lobby:1,puzzle:2,co_up:3};
  constructor(prefs,save,status){
    this.prefs=prefs;this.save=save;this.status=status;this.audio=null;this.gesture=false;this.generation=0;this.pending=false;this.scene=null;
    // Old releases stored 0/1 (Truc Van/Tinh An). New explicit choices
    // use the stable filename, never the current playlist position.
    const saved=Number.isInteger(prefs.musicTrack)?["truc-van.mp3","tinh-an.mp3"][Math.abs(prefs.musicTrack)%2]:prefs.musicTrack;
    const index=MusicDesk.tracks.findIndex(([,file])=>file===saved);
    this.track=index<0?0:index;this.restoreChoice=index>=0;
    this.update();
  }
  update(extra=""){
    if(this.status)this.status.textContent=this.prefs.musicEnabled?MusicDesk.tracks[this.track][0]+(extra?" · "+extra:""):"Nhạc nền tắt";
  }
  unlock(){this.gesture=true;if(this.prefs.musicEnabled)this.play();}
  play(){
    if(!this.gesture||!this.prefs.musicEnabled||this.pending||typeof globalThis.Audio!=="function")return;
    if(!this.audio){
      const audio=new Audio(new URL("./music/"+MusicDesk.tracks[this.track][1],import.meta.url).href);
      audio.preload="metadata";audio.addEventListener("ended",()=>{if(this.audio===audio&&this.prefs.musicEnabled)this.next(false)});
      audio.addEventListener("error",()=>{if(this.audio===audio)this.update("Không phát được")});
      this.audio=audio;
    }
    this.volume();if(!this.audio.paused)return;
    const generation=++this.generation,audio=this.audio;this.pending=true;
    Promise.resolve(audio.play()).then(()=>{
      if(this.audio===audio&&this.generation===generation){this.pending=false;this.update("Đang phát")}
    }).catch(()=>{if(this.audio===audio&&this.generation===generation){this.pending=false;this.update("Chạm để phát")}});
  }
  volume(){if(this.audio)this.audio.volume=Math.max(0,Math.min(1,Number(this.prefs.musicVolume)/100||0));}
  enable(value){this.prefs.musicEnabled=!!value;this.save();this.gesture=true;
    if(value)this.play();else{this.generation++;this.pending=false;this.audio?.pause();this.update();}
  }
  setScene(scene){
    const target=MusicDesk.scenes[scene];
    if(target===undefined||this.scene===scene)return;
    const first=this.scene===null;
    this.scene=scene;
    // First scene respects the stored choice; subsequent transitions are
    // transient, as is auto-next. Only an explicit next button saves a track.
    if(first&&this.restoreChoice)return;
    this.switchTrack(target);
  }
  switchTrack(index){
    if(this.track===index)return;
    this.generation++;this.pending=false;this.audio?.pause();this.audio=null;
    this.track=index;this.update();if(this.prefs.musicEnabled)this.play();
  }
  next(manual=true){
    const target=(this.track+1)%MusicDesk.tracks.length;
    if(manual){this.prefs.musicTrack=MusicDesk.tracks[target][1];this.restoreChoice=true;this.save();}
    this.switchTrack(target);
  }
}

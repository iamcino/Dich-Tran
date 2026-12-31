// Projection to #39 public intake: excludes the session, database, clocks,
// profile and any covered identity. Only an ordinary, naturally finished,
// standard-start/standard-pace game may be proposed for explicit consent.
// Intake v2 accepts only easy/medium/hard, not auto/master; never relabel them.
const RULES=new Set(['casual-v1','wxf-2018','cxa-2020']);
const NATURAL=new Set(['checkmate','no_moves','repetition','no_capture','perpetual_check','perpetual_chase','early_repetition','no_winning_chance']);
const COORD=/^[a-i][0-9][a-i][0-9]$/;
export function eligibleContribution(state,{covered=false,puzzle=false}={}){
 const s=state?.snapshot,setup=state?.setup,rules=state?.rules,engine=state?.engine;
 return !!(state?.source!=='local_device_unverified'&&state?.verified_by_host!==false&&!covered&&!puzzle&&s?.status==='finished'&&NATURAL.has(s.reason)&&
  RULES.has(s.ruleset)&&s.ruleset===setup?.ruleset&&rules?.pace==='standard'&&Number.isInteger(rules.rule_edition)&&
  setup.initial_board==null&&setup.initial_turn==null&&s.initial_board==null&&s.initial_turn==null&&
  Array.isArray(s.history)&&s.history.length===s.ply&&s.ply>0&&s.ply<=512&&s.history.every(m=>COORD.test(m))&&
  ['red','black','draw'].includes(s.winner)&&(!engine||(['red','black'].includes(engine.side)&&['easy','medium','hard'].includes(engine.level))));
}
export function contributionPayload(state,events,build,context){
 if(!eligibleContribution(state,context)||!Array.isArray(events)||!build||!/^[a-f0-9]{40}$/.test(build.head)||!/^[a-f0-9]{64}$/.test(build.wasm_sha256))throw Error('Kỳ phổ không đủ điều kiện');
 const s=state.snapshot,moves=[];let undo_count=0,rev=0;
 for(const event of events){
  if(event.rev!==++rev)throw Error('Nhật ký không liền revision');
  if(event.op==='move'&&COORD.test(event.move)){moves.push(event.move);}
  else if(event.op==='undo'&&Number.isInteger(event.plies)&&event.plies>0&&event.plies<=moves.length){undo_count+=event.plies;moves.splice(-event.plies);}
  else if(!['pause','resume','offer_draw','answer_draw'].includes(event.op))throw Error('Kỳ phổ không thuộc giao ước đóng góp');
 }
 if(rev!==s.rev||moves.length!==s.history.length||moves.some((m,i)=>m!==s.history[i]))throw Error('Nhật ký không khớp ván thật');
 const engine=state.engine;
 return {schema:'dt-public-game-v1',consent_version:'2026-12-v1',
  client_build:{head:build.head,wasm_sha256:build.wasm_sha256},ruleset:s.ruleset,rules_edition:state.rules.rule_edition,
  pace:'standard',start:'standard',mode:engine?'machine':'local',
  human_side:engine?(engine.side==='red'?'black':'red'):null,machine_level:engine?engine.level:null,
  undo_count,moves,result:{winner:s.winner}};
}

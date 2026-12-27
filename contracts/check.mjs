import fs from 'node:fs'
import assert from 'node:assert/strict'
let states=JSON.parse(fs.readFileSync(new URL('states.json',import.meta.url)))
const idx=s=>(9-Number(s[1]))*9+s.charCodeAt(0)-97
assert.equal(states.length,7)
assert.equal(states[0].legal.length,44)
for(const [i,s] of states.entries()){
 assert.equal(s.rev,i);assert.equal(s.board.length,90);assert.equal(s.ply,s.history.length)
 assert.equal(s.turn,s.ply%2?'black':'red')
 if(!i)continue
 let p=states[i-1],b=p.board.slice()
 if(i<=4){let m=s.history.at(-1);assert(p.legal.includes(m));b[idx(m.slice(2))]=b[idx(m)];b[idx(m)]=0}
 assert.deepEqual(s.board,b)
}
assert.equal(states[5].status,'paused');assert.equal(states[5].legal.length,0)
assert.deepEqual(states[6],{...states[4],rev:6})
console.log('OK 7 snapshots • 4 moves • pause • resume')
const codes=JSON.parse(fs.readFileSync(new URL('rulesets.json',import.meta.url)))
assert.equal(codes.v,1)
assert.equal(codes.default,'casual-v1')
assert.deepEqual(codes.rulesets,['casual-v1','wxf-2018','cxa-2020'])
assert.deepEqual(Object.keys(codes.end_reasons),['checkmate','no_moves','repetition','no_capture','perpetual_check','perpetual_chase','timeout','resign','early_repetition','no_winning_chance','agreement'])
assert.equal(codes.end_reasons.perpetual_check,'decisive')
assert.equal(codes.end_reasons.perpetual_chase,'decisive')
assert.equal(codes.end_reasons.early_repetition,'decisive')
assert.equal(codes.end_reasons.no_winning_chance,'draw')
assert.equal(codes.end_reasons.agreement,'draw')
assert(states.every(s=>s.ruleset===codes.default))
console.log('OK v1 ruleset and end-reason codes')

const draw=JSON.parse(fs.readFileSync(new URL('draw-negotiation.json',import.meta.url)))
assert.equal(draw.v,1)
assert.equal(draw.offer.op,'offer_draw')
assert.equal(draw.accept.op,'answer_draw')
assert.equal(draw.accept.accept,true)
assert.equal(draw.decline.op,'answer_draw')
assert.equal(draw.decline.accept,false)
for(const cmd of [draw.offer,draw.accept,draw.decline]) {
 assert.equal(cmd.v,1);assert.equal(cmd.match_id,'DT01');assert.equal(typeof cmd.request_id,'string')
}
assert.equal(draw.pending.offer_rev,draw.offer.expected_rev+1)
assert.equal(draw.accept.expected_rev,draw.pending.offer_rev)
assert.equal(draw.decline.expected_rev,draw.pending.offer_rev)
assert.deepEqual(draw.accepted_result,{status:'finished',winner:'draw',reason:'agreement',rev:6,ply:4})
assert.deepEqual(draw.rejected_result,{status:'active',rev:6,ply:4})
console.log('OK v1 draw negotiation wire fixture (Host implementation pending)')

const coup = JSON.parse(fs.readFileSync(new URL('co-up-views.json', import.meta.url)));
assert.equal(coup.v,2);
assert.equal(coup.ruleset,'co-up-v1');
const [cr,cb,cp] = coup.views;
for (const v of coup.views) {
  assert.equal(v.v,2);
  assert.equal(v.board.length,90);
  assert.equal(v.ply,v.plies.length);
  assert.equal(v.rev,2);
  assert.equal(v.ruleset,'co-up-v1');
  assert.equal(v.board.every(x=>Number.isInteger(x)&&x>=-8&&x<=8),true);
  assert.equal(v.board.filter(x=>Math.abs(x)===8).length,27);
}
assert.deepEqual(cr.plies, cp.plies);
assert.deepEqual(cr.unseen, cp.unseen);
assert.equal(Object.hasOwn(cr.plies[1].captured,'piece'),false);
assert.equal(Object.hasOwn(cp.plies[1].captured,'piece'),false);
assert.equal(cb.plies[1].captured.piece,7);
assert.deepEqual(cr.unseen.red,[2,2,1,2,2,5]);
assert.deepEqual(cb.unseen.red,[2,2,1,2,2,4]);
assert.deepEqual(cr.board,cb.board);
assert.deepEqual(cr.legal,cb.legal);
console.log('OK co-up v2 projected golden views (Host integration pending)');

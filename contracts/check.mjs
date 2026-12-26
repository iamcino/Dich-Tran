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
assert.deepEqual(Object.keys(codes.end_reasons),['checkmate','no_moves','repetition','no_capture','perpetual_check','perpetual_chase','timeout','resign'])
assert.equal(codes.end_reasons.perpetual_check,'decisive')
assert.equal(codes.end_reasons.perpetual_chase,'decisive')
assert(states.every(s=>s.ruleset===codes.default))
console.log('OK v1 ruleset and end-reason codes')

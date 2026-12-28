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
console.log('OK v1 draw negotiation wire fixture')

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
console.log('OK co-up v2 projected golden views (structural fixture; native integration tested separately)');

// M3 structural fixtures only; actual Rules and typed edge validation run in Rust.
const pf=JSON.parse(fs.readFileSync(new URL('puzzle-v1.json',import.meta.url)));
const af=JSON.parse(fs.readFileSync(new URL('analysis-v1.json',import.meta.url)));
assert(pf.fixture_only && af.fixture_only);
const privateKeys=new Set(['solution','solution_version','solution_sha256','lines','reference_move','proof_tree']);
function assertNoSolution(o){
 if(o===null || typeof o!=='object') return;
 for(const [k,v] of Object.entries(o)){assert(!privateKeys.has(k),`unexpected secret field ${k}`);assertNoSolution(v);}
}
for(let i=0;i<pf.public.length;i++){
 const p=pf.public[i],a=pf.attempts[i],g=pf.assessments[i];
 assertNoSolution(p);assertNoSolution(a);
 assert.equal(p.v,1);assert.equal(p.start.board.length,90);assert.equal(p.start.kind,'fresh');
 assert(p.start.board.every(n=>Number.isInteger(n)&&n>=-7&&n<=7));
 assert.deepEqual(p.key,a.puzzle);assert.deepEqual(p.terms,a.terms);
 assert.equal(p.verification,'verified');assert.equal(pf.capabilities.puzzles_v1,p.key.catalog_version);
 assert.equal(a.state.ruleset,a.terms.ruleset);assert.deepEqual(a.state.initial_board,p.start.board);
 assert.equal(a.state.initial_turn,p.start.turn);assert.equal(a.state.ply,a.state.history.length);
 const b=p.start.board.slice();
 for(const m of a.state.history){b[idx(m.slice(2))]=b[idx(m.slice(0,2))];b[idx(m.slice(0,2))]=0;}
 assert.deepEqual(b,a.state.board);
 assert.equal(g.actual_solver_moves,1);assert.equal(g.attempt_id,a.attempt_id);
 assert.equal(g.attempt_rev,a.attempt_rev);assert(g.points<=g.max_points);
}
assert.equal(pf.study_attempt.mode,'study');assert(pf.study_attempt.solution_seen);
assert.equal(pf.study.attempt_rev,pf.study_attempt.attempt_rev);
assert.deepEqual(pf.study.puzzle,pf.study_attempt.puzzle);
assert.notDeepEqual(pf.study.lines[0].moves,pf.attempts[0].state.history);
assert.equal(pf.assessments[0].comparison,'equivalent');
assert.equal(pf.attempts[1].state.reason,'no_winning_chance');
assert.equal(pf.reveal.action.op,'reveal_solution');
for(const r of af.reports){
 assert.equal(r.v,1);assertNoSolution(r.job);
 assert.equal(r.assessed_moves,r.moves.filter(m=>m.quality!==null).length);
 const source=r.job.source.kind==='puzzle'?r.job.source.attempt.state:r.job.source.state;
 for(const m of r.moves){assert.equal(m.played,source.history[m.ply-1]);}
 if(r.status==='cancelled'){assert.equal(r.moves.length,0);assert.equal(r.game_quality,null);assert.equal(r.attempt_assessment,null);}
}
assert.equal(af.reports[1].status,'provisional');
assert.equal(af.reports[1].game_quality,null);
assert.equal(af.profile.estimate,null);
assert.equal(af.profile.scored_moves,1);
assert(af.profile.trend[0].utc_day<af.profile.trend[1].utc_day);
console.log('OK M3 puzzle/analysis structural fixture (synthetic; Host/engine integration tested separately)');

// Observed completion is not a forced/optimal proof; score coverage is explicit.
assert.equal(pf.observed_completion.evidence,'observed_terminal');
assert.equal(pf.observed_completion.comparison,'unproven');
assert.equal(af.reports[3].status,'provisional');
assert.equal(af.reports[3].assessed_moves,1);
assert.equal(af.reports[3].eligible_moves,2);
assert.equal(af.reports[3].game_quality,100);
assert.equal(af.reports[4].attempt_assessment.evidence,'observed_terminal');
console.log('OK M3 observed-vs-proven and partial-quality presentation fixtures');

// Production Cino UI pin: docs, both draw consumers and resolved lock agree.
// The historical contracts/ui-probe workspace has its own intentional pin.
const readRepo = path => fs.readFileSync(new URL('../' + path, import.meta.url), 'utf8');
function onlyMatch(text, regex, label) {
 const matches = [...text.matchAll(regex)];
 assert.equal(matches.length, 1, label + ': expected exactly one match');
 return matches[0];
}
function cinoRev(path) {
 const line = onlyMatch(readRepo(path), /^cino-ui\s*=\s*\{[^\r\n]+\}\s*$/gm, path)[0];
 assert.match(line, /git\s*=\s*"https:\/\/github\.com\/iamcino\/Cino-UI"/, path + ': Cino UI source');
 assert.match(line, /features\s*=\s*\[\s*"draw"\s*\]/, path + ': production draw feature');
 return onlyMatch(line, /\brev\s*=\s*"([0-9a-f]{40})"/g, path + ': full rev')[1];
}
const desktopRev = cinoRev('crates/desktop/Cargo.toml');
const renderRev = cinoRev('crates/render/Cargo.toml');
assert.equal(renderRev, desktopRev, 'desktop/render Cino UI rev mismatch');
const cinoLock = onlyMatch(readRepo('Cargo.lock'),
 /^\[\[package\]\]\r?\nname = "cino-ui"\r?\nversion = "([^"]+)"\r?\nsource = "([^"]+)"\r?$/gm,
 'Cargo.lock Cino UI');
const [, cinoVersion, cinoSource] = cinoLock;
assert.equal(cinoSource, 'git+https://github.com/iamcino/Cino-UI?rev=' + desktopRev + '#' + desktopRev,
 'Cargo.lock Cino UI source/rev mismatch');
const pinDoc = cinoVersion + ', draw, [commit ' + desktopRev.slice(0, 7) +
 '](https://github.com/iamcino/Cino-UI/commit/' + desktopRev + ')';
assert.equal(onlyMatch(readRepo('README.md'), /^\| Cino UI \| (.+) \|\r?$/gm, 'README Cino UI row')[1],
 pinDoc, 'README Cino UI version/rev mismatch');
assert.equal(onlyMatch(readRepo('crates/desktop/README.md'), /^Cino UI (.+)\.\r?$/gm, 'desktop README Cino UI line')[1],
 pinDoc, 'desktop README Cino UI version/rev mismatch');
console.log('OK Cino UI production pin ' + cinoVersion + ' / ' + desktopRev);

const pose=require('./pose.cjs'),hop=require('./hop.cjs'),rig=require('./rig.json'),assert=require('assert')
const dist=(a,b)=>Math.hypot(a[0]-b[0],a[1]-b[1])
let max=0
for(let n=0;n<1001;n++){
const {drop,tuck,height}=hop(n/1000)
for(let i=0;i<2;i++){
const {hip,knee,ankle}=rig.phase5.legs[i]
let {A,K}=pose.solve(i,drop,tuck,false)
max=Math.max(max,Math.abs(dist(K,A)-dist(knee,ankle)),Math.abs(dist([hip[0],hip[1]+drop],K)-dist(hip,knee)))
if(height===0)assert.deepStrictEqual(A,ankle)
}}
assert(max<1e-9)
console.log('1001 poses checked, max length error',max)

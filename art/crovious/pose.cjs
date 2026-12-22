const fs=require('fs'),upper=require('./upper.cjs'),{legs,old,smooth}=require('./rig.json').phase5
const asset=n=>fs.readFileSync(__dirname+'/parts/'+n+'.svg','utf8').replace(/^<svg[^>]*>/,'').replace(/<\/svg>\s*$/,'')
const layers=legs.map((_,i)=>['b7_thigh','b8_shin','b9_foot_flat'].map(n=>asset(n+(i?'_far':''))))
const grip=asset('b10_foot_grip'),rad=180/Math.PI
const move=(x,dx,dy)=>'<g transform="translate('+dx+' '+dy+')">'+x+'</g>'
const rotate=(x,a,p)=>'<g transform="rotate('+a+' '+p.join(' ')+')">'+x+'</g>'
const dist=(a,b)=>Math.hypot(b[0]-a[0],b[1]-a[1])
const angle=(a,b)=>Math.atan2(b[1]-a[1],b[0]-a[0])
function solve(i,drop,tuck,perch){
 const {hip:h,knee:k,ankle:a}=legs[i],H=[h[0],h[1]+drop],A=[a[0]-tuck*(i?10:18),a[1]-25*tuck+(perch&&i?10:0)]
 const l=dist(h,k),s=dist(k,a),d=dist(H,A)
 if(d>l+s+.001||d<Math.abs(l-s))throw Error('Unreachable leg pose')
 const theta=angle(H,A)+Math.acos(Math.min(1,(l*l+d*d-s*s)/(2*l*d)))
 const K=[H[0]+l*Math.cos(theta),H[1]+l*Math.sin(theta)]
 const [thigh,shin,foot]=layers[i]
 const t=move(rotate(thigh,(theta-angle(h,k))*rad,h),0,drop)
 const sh=move(rotate(shin,(angle(K,A)-angle(k,a))*rad,k),K[0]-k[0],K[1]-k[1])
 const f=perch?move(grip,A[0]-520,A[1]-1096):move(rotate(foot,tuck*(i?16:21),a),A[0]-a[0],A[1]-a[1])
 return {t,sh,f,K,A}
}
function pose({drop=0,tuck=0,height=0,perch=false,articulated=false,...o}={}){
 if(o.full===false||!(articulated||drop||tuck||height||perch))return upper(o)
 if(perch)drop+=16
 let scene=upper({...o,separate:false}).replace(old,smooth)
 const [near,far]=[0,1].map(i=>solve(i,drop,tuck,perch))
 const i=scene.indexOf('<g fill="#928878"'),j=scene.indexOf('</g>',i)+4
 const behind=move(scene.slice(0,i),0,drop)+far.sh+far.f+near.sh+near.f+far.t+near.t
 return move(behind+move(scene.slice(j),0,drop),0,-height)
}
module.exports=pose
module.exports.solve=solve

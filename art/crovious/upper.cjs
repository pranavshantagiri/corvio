const fs=require('fs'),rig=require('./rig.json'),face=require('./face.cjs')
const load=n=>fs.readFileSync(__dirname+'/parts/'+n+'.svg','utf8').replace(/^<svg[^>]*>/,'').replace(/<\/svg>\s*$/,'')
const [body,fold,upper,middle,tip,tail]=['b1_body','b2_wing_folded','b3_wing_upper','b4_wing_middle','b5_wing_tip','b6_tail'].map(load)
const group=(t,x)=>'<g transform="'+t+'">'+x+'</g>'
const rot=(p,a,x)=>a?group('rotate('+a+' '+p.join(' ')+')',x):x
const {shoulder,elbow,wrist}=rig.phase4
function wing([u,m,t],extension){
const outer=rot(elbow,m-u,rot(wrist,t-m,tip)+middle)
const tucked=group('translate(407 696) scale('+(0.28+0.72*extension)+' 1) translate(-407 -696)',outer)
return rot(shoulder,u,tucked+upper)}
function pose({angles=null,tailAngle=0,foldAngle=0,reach=1,separate=false,full=true,...opt}={}){
if(!full)return face(opt)
let x=face({...opt,full:true})
if(separate){const legs=x.slice(x.indexOf('<g fill="#928878"'),x.indexOf('</g>')+4);x=tail+legs+body+face({...opt,full:false})+fold}
const w=angles?wing(angles,reach):rot(shoulder,foldAngle,fold)
const model=angles&&reach<1?w+'<g opacity="'+Math.max(0,1-reach*3)+'">'+fold+'</g>':w
if(tailAngle)x=x.replace(/<path id="tail"[^>]+\/>/,rot(rig.phase4.tail,tailAngle,tail))
return x.replace(fold,model)}
module.exports=pose

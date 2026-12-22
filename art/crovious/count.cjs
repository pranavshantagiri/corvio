// Four beats, then the singer's entrance. Drive with playback position.
module.exports=function count(b){
 const ease=x=>.5-.5*Math.cos(Math.PI*Math.min(1,Math.max(0,x)))
 const pulse=(a,c,d,e)=>ease((b-a)/(c-a))-ease((b-d)/(e-d))
 return {foldAngle:18*pulse(3.02,3.73,3.78,4.08)-1.4*pulse(4.02,4.12,4.13,4.35),listen:0.62*pulse(2.88,3.52,3.85,4.3)}
}

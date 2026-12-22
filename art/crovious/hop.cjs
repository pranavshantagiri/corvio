// Time since success cue in seconds. Call once per cue.
module.exports=function hop(t){
 const ease=x=>.5-.5*Math.cos(Math.PI*Math.min(1,Math.max(0,x)))
 const ramp=(a,b,c,d)=>ease((t-a)/(b-a))-ease((t-c)/(d-c))
 const u=Math.max(0,Math.min(1,(t-.24)/.36)),air=4*u*(1-u)
 const drop=26*ramp(0,.15,.15,.24)+22*ramp(.6,.685,.685,.88)
 return {drop,height:104*air,tuck:Math.sin(Math.PI*u)**2,tailAngle:3.5*air-drop*.08,listen:.36*ramp(.13,.35,.49,.78)}
}

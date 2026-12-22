const fs=require('fs'),rig=require('./rig.json'),parts={}
for(let n in rig.parts)parts[n]=fs.readFileSync(__dirname+'/parts/'+n+'.svg','utf8').replace(/^<svg[^>]*>/,'').replace(/<\/svg>\s*$/,'')
const src=fs.readFileSync(__dirname+'/master.svg','utf8'),get=n=>src.split('\n').find(x=>x.includes('id="'+n+'"'))
const crest=parts.a10_crest,throat=parts.a11_throat,bib=get('throat')
const start='M414 289C376 255 363 210 391 217L443 225C397 176 410 124 432 136'
const split=x=>x.replace(start+'C540 200 624 152 725 185','M414 289C456 211 518 176 581.125 172.125C628.25 172.25 674.5 168.5 725 185')
const open=s=>s.replace('L862 552C862 610 882 613 888 686','Q790 441 786 479C797 557 875 570 888 686')
const lowerBody=src.slice(src.indexOf('<path id="tail"'),src.indexOf('<path id="silhouette"')),wing=get('wing')+get('coverts')
const tr=(x,s)=>'<g transform="'+s+'">'+x+'</g>',rot=(x,a,p)=>a?tr(x,'rotate('+a+' '+p+')'):x
function face({listen=0,voice=0,full=false,rest=false,arm=null,spin=0,happy=false}={}){
const a=parts, bill=voice>0, scalp=rot(crest,listen*15,'550 215'), collar=rot(throat,-7*voice,'780 607')
let base=listen?split(get('silhouette')):get('silhouette')
let x=full?lowerBody+(listen?scalp:'')+(bill?open(base):base)+(voice?collar:bib)+wing:scalp+collar+(bill?a.a1_head_open:a.a1_head)
x+=happy?rot(a.a6_vinyl_base,spin,'664 394')+a.a8_happy:rot(a.a6_eye_record,spin,'664 394')
if(rest)x+=a.a7_eyelid_rest
if(arm!==null)x+=rot(a.a9_brow,arm,'552 225')
return x+rot(bill?a.a3_beak_lower_open:a.a3_beak_lower,20*voice,'786 479')+rot(a.a2_beak_upper,-18*voice,'786 479')}
module.exports=face

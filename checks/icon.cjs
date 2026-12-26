const sharp=require('sharp'),fs=require('fs');
(async()=>{
 const svg=fs.readFileSync('ui/logo.svg','utf8');
 const icon=svg.replace('<defs>', '<rect x="0" y="0" width="64" height="64" rx="14" fill="#0b0f1b"/><defs>').replace('<g transform','<g transform="translate(5.12 5.12) scale(.84)"><g transform').replace('</svg>','</g></svg>');
 const sizes=[16,24,32,48,64,128,256],header=Buffer.alloc(6+16*sizes.length);
 header.writeUInt16LE(1,2);header.writeUInt16LE(sizes.length,4);
 let off=header.length,parts=[header];
 for(let i=0;i<sizes.length;i++){
   let size=sizes[i],img=await sharp(Buffer.from(icon),{density:360}).resize(size).png().toBuffer(),p=6+i*16;
   header[p]=header[p+1]=size%256;header.writeUInt16LE(1,p+4);header.writeUInt16LE(32,p+6);
   header.writeUInt32LE(img.length,p+8);header.writeUInt32LE(off,p+12);parts.push(img);off+=img.length;
 }
 fs.writeFileSync('ui/orbit.ico',Buffer.concat(parts));
})();
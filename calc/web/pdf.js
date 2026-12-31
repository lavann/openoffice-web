'use strict';

// The preview already resolves print areas, hidden cells, titles and manual
// breaks. Export only its visible values. Never serialize markup or formulas.
function calcPreviewPdf(container, options={}) {
  let [pageWidth,pageHeight]=options.paper==='letter'?[612,792]:
    options.paper==='legal'?[612,1008]:[595.28,841.89];
  if (options.landscape) [pageWidth,pageHeight]=[pageHeight,pageWidth];
  const margin=36;
  const printable=pageWidth-2*margin, top=pageHeight-margin-27;
  const bottom=margin+22, lineHeight=12, fontSize=9;
  const objects=[null,null,null], pageIds=[];
  const canvas=document.createElement('canvas'), ctx=canvas.getContext('2d');
  if (!ctx) throw new Error('PDF text measurement is unavailable. Use Print instead.');
  const fonts=['Helvetica','Helvetica-Bold','Helvetica-Oblique','Helvetica-BoldOblique'];
  const put=body=>objects.push(body)-1;
  const refs=fonts.map((font,i)=>'/F'+i+' '+put('<< /Type /Font /Subtype /Type1 /BaseFont /'+font+' /Encoding /WinAnsiEncoding >>')+' 0 R').join(' ');
  const fixed=n=>String(Number(n.toFixed(3)));
  const specials='€\u0000‚ƒ„…†‡ˆ‰Š‹Œ\u0000Ž\u0000\u0000‘’“”•–—˜™š›œ\u0000žŸ';
  function hex(text) {
    let bytes='';
    for (const ch of text) {
      let n=ch.codePointAt(0);
      if (n<32 || (n>126 && n<160) || n>255) {
        const i=specials.indexOf(ch);
        if (i<0 || !n) throw new Error('This text needs another font. Choose Print to keep the original characters.');
        n=128+i;
      }
      bytes+=n.toString(16).padStart(2,'0');
    }
    return '<'+bytes+'>';
  }
  function ink(css,fallback) {
    const rgb=css?.match(/^rgba?\((\d+),\s*(\d+),\s*(\d+)/);
    return rgb ? rgb.slice(1).map(v=>fixed(Number(v)/255)).join(' ') : fallback;
  }
  function measure(text,face,size=fontSize) {
    ctx.font=(face&2?'italic ':'')+(face&1?'bold ':'')+size+'px Arial, sans-serif';
    return ctx.measureText(text).width;
  }
  function wrap(text,face,width) {
    const out=[];
    for (const part of text.split(/\r\n?|\n/)) {
      if (measure(part,face)<=width) {out.push(part);continue;}
      let line='',n=0;
      for (const ch of part) {
        const advance=measure(ch,face);
        if (advance>width) throw new Error('The columns are too narrow for PDF. Preview fewer columns or use Print.');
        if (n+advance>width) {out.push(line);line='';n=0;}
        line+=ch;
        n+=advance;
      }
      out.push(line);
    }
    return out;
  }
  let stream='', y=0, cells=0, glyphs=0, bytes=0;
  function draw(text,x,baseline,size,face,colour) {
    if (!text) return;
    stream+=colour+' rg BT /F'+face+' '+size+' Tf '+fixed(x)+' '+fixed(baseline)+' Td '+hex(text)+' Tj ET\n';
  }
  function finish() {
    if (options.numbers!==false) draw('Page '+(pageIds.length+1),margin,margin-5,9,0,'0.3 0.35 0.33');
    const content=put('<< /Length '+stream.length+' >>\nstream\n'+stream+'endstream');
    bytes+=stream.length;
    if (bytes>48*1024*1024 || pageIds.length>=1000) throw new Error('This PDF is too large. Select a smaller range.');
    pageIds.push(put('<< /Type /Page /Parent 2 0 R /MediaBox [0 0 '+pageWidth+' '+pageHeight+
      '] /Resources << /Font << '+refs+' >> >> /Contents '+content+' 0 R >>'));
  }
  for (const section of container.children) {
    const table=section.querySelector('table');
    const title=options.labels===false?'':section.querySelector('h3').textContent;
    let columnCount=0;
    const layout=Array.from(table.rows,row=>({
      header:row.parentNode===table.tHead,
      fields:Array.from(row.cells,td=>{
        const text=td.textContent.replace(/\t/g,'    ');
        if (++cells>25000 || (glyphs+=text.length)>1500000)
          throw new Error('Choose a smaller range for PDF export.');
        const style=td.style;
        const face=Number(style.fontWeight==='bold'||Number(style.fontWeight)>=600)+
          2*Number(style.fontStyle==='italic'||style.fontStyle==='oblique');
        return {text,face,align:style.textAlign,
          foreground:ink(style.color,'0.09 0.14 0.12'),background:ink(style.backgroundColor,null)};
      })
    }));
    for (const row of layout) columnCount=Math.max(columnCount,row.fields.length);
    if (!columnCount) throw new Error('A print section has no visible cells. Check the print range.');
    const widths=Array(columnCount).fill(50);
    for (const row of layout) row.fields.forEach(({face,text},i)=>{
      widths[i]=Math.max(widths[i],Math.min(260,measure(text,face)+14));
    });
    const factor=printable/widths.reduce((a,b)=>a+b,0);
    for (let c=0;c<widths.length;c++) widths[c]*=factor;
    let repeated=0;
    for (const row of layout) {
      let lines=1;
      row.fields.forEach((field,c)=>{
        field.lines=wrap(field.text,field.face,widths[c]-9);
        lines=Math.max(lines,field.lines.length);
      });
      row.height=lines*lineHeight+7;
      if (row.header) repeated+=row.height;
    }
    function render(row) {
      const h=row.height;
      let x=margin;
      row.fields.forEach((field,col)=>{
        const w=widths[col];
        const rect=[x,y-h,w,h].map(fixed).join(' ')+' re ';
        const fill=field.background || (row.header?'0.92 0.96 0.94':null);
        if (fill) stream+=fill+' rg '+rect+'f\n';
        if (options.grid!==false) stream+='0.76 0.8 0.78 RG 0.45 w '+rect+'S\n';
        for (let i=0;i<field.lines.length;i++) {
          const line=field.lines[i], available=Math.max(0,w-9-measure(line,field.face));
          const offset=field.align==='right'?available:field.align==='center'?available/2:0;
          draw(line,x+4+offset,y-13-i*lineHeight,fontSize,field.face,field.foreground);
        }
        x+=w;
      });
      y-=h;
    }
    function begin() {
      stream='';
      if (measure(title,1,12)>printable) throw new Error('The sheet title is too long for this page. Use Print instead.');
      draw(title,margin,pageHeight-margin-8,12,1,'0.07 0.27 0.2');
      y=top;
      for (const row of layout) if (row.header) render(row);
    }
    if (repeated>top-bottom) throw new Error('The headings are taller than the page. Change the repeating rows.');
    begin();
    for (const row of layout) {
      if (row.header) continue;
      if (row.height+repeated>top-bottom) throw new Error('A row is taller than the PDF page. Use Print instead.');
      if (y-row.height<bottom) {finish();begin();}
      render(row);
    }
    finish();
  }
  if (!pageIds.length) throw new Error('Choose a print range first.');
  if (options.pages?.trim()) {
    const selected=new Set();
    for (const item of options.pages.split(',')) {
      const hit=/^\s*([1-9]\d*)\s*(?:[-–]\s*([1-9]\d*)\s*)?$/.exec(item);
      if (!hit) throw new Error('Enter page numbers such as 1, 3-5.');
      const start=Number(hit[1]), end=Number(hit[2]||hit[1]);
      if (start>end || end>pageIds.length)
        throw new Error('Choose pages in order within 1–'+pageIds.length+'.');
      for (let number=start;number<=end;number++) selected.add(number);
    }
    const keep=pageIds.filter((_,index)=>selected.has(index+1));
    // Remove both page and content from the object table. Unselected
    // values must never survive in unreachable streams inside the file.
    for (const [index,id] of pageIds.entries()) {
      if (!selected.has(index+1)) {
        objects[id]='null';
        objects[id-1]='null';
      }
    }
    pageIds.splice(0,pageIds.length,...keep);
  }
  objects[1]='<< /Type /Catalog /Pages 2 0 R >>';
  objects[2]='<< /Type /Pages /Count '+pageIds.length+' /Kids ['+pageIds.map(id=>id+' 0 R').join(' ')+'] >>';
  // All PDF syntax is ASCII, including hex-encoded cell strings, so the
  // cross-reference offsets are byte counts even for accented labels.
  let body='%PDF-1.4\n', offsets='0000000000 65535 f \n';
  for (let i=1;i<objects.length;i++) {
    offsets+=String(body.length).padStart(10,'0')+' 00000 n \n';
    body+=i+' 0 obj\n'+objects[i]+'\nendobj\n';
  }
  const xref=body.length;
  body+='xref\n0 '+objects.length+'\n'+offsets+'trailer\n<< /Size '+objects.length+' /Root 1 0 R >>\nstartxref\n'+xref+'\n%%EOF\n';
  return new TextEncoder().encode(body);
}

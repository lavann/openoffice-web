'use strict';

// The preview already resolves print areas, hidden cells, titles and manual
// breaks. Export only its visible values. Never serialize markup or formulas.
function calcPreviewPdf(container, options={}) {
  let [pageWidth,pageHeight]=options.paper==='letter'?[612,792]:
    options.paper==='legal'?[612,1008]:[595.28,841.89];
  if (options.landscape) [pageWidth,pageHeight]=[pageHeight,pageWidth];
  const margins=options.margins??[12.7,12.7,12.7,12.7];
  const axes=options.fitAxes;
  if (axes && (!axes.some(Boolean) || axes.some(n=>!Number.isInteger(n) || n<0 || n>1000)))
    throw new Error('Set a width or height between 1 and 1,000 pages.');
  const fit=axes ? axes[1] : options.fitPages ?? 0;
  if (!Number.isInteger(fit) || fit<0 || fit>1000) throw new Error('Choose 1 to 1,000 pages.');
  const zoom=fit || axes ? 1 : (options.scale??100)/100;
  if (margins.length!==4 || margins.some(x=>!Number.isFinite(x)||x<0) || !Number.isFinite(zoom) || zoom<0.1 || zoom>4)
    throw new Error('Set non-negative margins and a scale between 10% and 400%.');
  const [left,right,above,below]=margins.map(mm=>mm*72/25.4);
  const areas=options.bands;
  const header=areas?.slice(0,3).some(Boolean),footer=areas?.slice(3).some(Boolean);
  const printable=pageWidth-left-right, top=pageHeight-above-(header?22:options.labels===false?0:27);
  const bottom=below+(footer || options.numbers!==false?22:0), lineHeight=12*zoom, fontSize=9*zoom;
  if (printable<72 || top-bottom<lineHeight+7)
    throw new Error('The margins leave too little space. Reduce them or choose larger paper.');
  const objects=[null,null,null], pageIds=[];
  const canvas=document.createElement('canvas'), ctx=canvas.getContext('2d');
  if (!ctx) throw new Error('PDF text measurement is unavailable. Use Print instead.');
  const fonts=['Helvetica','Helvetica-Bold','Helvetica-Oblique','Helvetica-BoldOblique'];
  const put=body=>objects.push(body)-1;
  const refs=fonts.map((font,i)=>'/F'+i+' '+put('<< /Type /Font /Subtype /Type1 /BaseFont /'+font+' /Encoding /WinAnsiEncoding >>')+' 0 R').join(' ');
  const fixed=n=>String(Number(n.toFixed(3)));
  const specials='€\u0000‚ƒ„…†‡ˆ‰Š‹Œ\u0000Ž\u0000\u0000‘’“”•–—˜™š›œ\u0000žŸ';
  // Only page-local references are recorded during layout. Create glyph
  // resources after page selection so excluded headings and labels never
  // appear in a font map. No font files are opened or shipped.
  const glyphsByPage=new Map(), encodedRuns=new Map();
  let runSet;
  function type3(text,face) {
    if (text.length>120 || /[\u0000-\u001f\u007f-\u009f]/.test(text))
      throw new Error('Use Print for this long or unsupported label.');
    const key=face+' '+text;
    let entry=encodedRuns.get(key);
    if (!entry) {
      entry={text,face};
      encodedRuns.set(key,entry);
    }
    if (!runSet.refs.has(entry)) {
      let bank=runSet.banks[runSet.banks.length-1];
      if (!bank || bank.entries.length===90) {
        bank={name:'U'+runSet.banks.length,entries:[]};
        runSet.banks.push(bank);
      }
      bank.entries.push(entry);
      runSet.refs.set(entry,{font:bank.name,code:'<'+(32+bank.entries.length).toString(16)+'>'});
    }
    return runSet.refs.get(entry);
  }
  const streamObject=data=>put('<< /Length '+data.length+' >>\nstream\n'+data+'endstream');
  function embedRun(entry) {
    if (entry.shape) return;
    const {text,face}=entry;
    const scale=80, unit=1000/scale, inset=16, baseline=98;
    const tile=document.createElement('canvas');
    const width=measure(text,face,scale);
    tile.width=Math.ceil(width)+inset*2;
    tile.height=132;
    if (!width || tile.width>6400 || bytes+Math.ceil(tile.width/8)*tile.height*2>48*1024*1024)
      throw new Error('This PDF needs too much font data. Choose a smaller range or use Print.');
    const painter=tile.getContext('2d',{willReadFrequently:true});
    if (!painter) throw new Error('Use Print for this font.');
    painter.font=ctx.font;
    painter.textBaseline='alphabetic';
    painter.fillText(text,inset,baseline);
    const alpha=painter.getImageData(0,0,tile.width,tile.height).data;
    const nybbles='0123456789ABCDEF';
    let inked=false, mask='';
    for (let y=0;y<tile.height;y++) {
      let bits=0;
      for (let x=0;x<tile.width;x++) {
        if (alpha[(y*tile.width+x)*4+3]>=96) {
          bits|=128>>(x%8);
          inked=true;
        }
        if (x%8===7 || x===tile.width-1) {
          mask+=nybbles[bits>>4]+nybbles[bits&15];
          bits=0;
        }
      }
    }
    if (!inked && text.trim()) throw new Error('The browser could not draw a label. Use Print instead.');
    const advance=fixed(width*unit);
    const bounds=[-inset,(baseline-tile.height),tile.width-inset,baseline].map(n=>fixed(n*unit)).join(' ');
    const proc=advance+' 0 '+bounds+' d1\nq\n'+[tile.width*unit,0,0,tile.height*unit,-inset*unit,
      (baseline-tile.height)*unit].map(fixed).join(' ')+' cm\n'+
      'BI /W '+tile.width+' /H '+tile.height+' /BPC 1 /IM true /D [1 0] /F /AHx ID\n'+mask+'>\nEI\nQ\n';
    let utf16='';
    for (let i=0;i<text.length;i++) utf16+=text.charCodeAt(i).toString(16).padStart(4,'0');
    entry.shape=streamObject(proc);
    entry.advance=advance;
    entry.unicode=utf16;
    bytes+=proc.length;
  }
  function embedFont(bank) {
    for (const entry of bank.entries) embedRun(entry);
    const widths=bank.entries.map(entry=>entry.advance).join(' ');
    const codes=bank.entries.map((_,i)=>'/g'+i).join(' ');
    const shapes=bank.entries.map((entry,i)=>'/g'+i+' '+entry.shape+' 0 R').join(' ');
    const mappings=bank.entries.map((entry,i)=>'<'+(33+i).toString(16)+'> <'+entry.unicode+'>').join('\n');
    const limit=32+bank.entries.length;
    const cmap='/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n'+
      '/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n'+
      '/CMapName /'+bank.name+'ToUnicode def\n/CMapType 2 def\n'+
      '1 begincodespacerange\n<21> <'+limit.toString(16)+'>\nendcodespacerange\n'+
      bank.entries.length+' beginbfchar\n'+mappings+'\nendbfchar\nendcmap\n'+
      'CMapName currentdict /CMap defineresource pop\nend\nend\n';
    bytes+=cmap.length;
    const max=Math.ceil(Math.max(...bank.entries.map(e=>Number(e.advance))))+220;
    return put('<< /Type /Font /Subtype /Type3 /FontBBox [-200 -425 '+max+' 1225] /FontMatrix [0.001 0 0 0.001 0 0] '+
      '/CharProcs << '+shapes+' >> /Encoding << /Type /Encoding /Differences [33 '+codes+'] >> '+
      '/FirstChar 33 /LastChar '+limit+' /Widths ['+widths+'] /Resources << >> /ToUnicode '+streamObject(cmap)+' 0 R >>');
  }
  function hex(text) {
    let bytes='';
    for (const ch of text) {
      let n=ch.codePointAt(0);
      if (n<32 || (n>126 && n<160) || n>255) {
        const i=specials.indexOf(ch);
        if (i<0 || !n) return null;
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
    function show(part,left,encoded) {
      const {font,code}=encoded===null?type3(part,face):{font:'F'+face,code:encoded};
      stream+=colour+' rg BT /'+font+' '+size+' Tf '+fixed(left)+' '+fixed(baseline)+' Td '+code+' Tj ET\n';
    }
    const encoded=hex(text);
    if (encoded!==null) return show(text,x,encoded);
    if (text.length>120) throw new Error('Use Print for this long or unsupported label.');
    // Reuse individual glyphs in non-joining scripts. Keep combining marks
    // and contextual scripts together for shaping in the browser.
    if (/^[\p{Script=Latin}\p{Script=Greek}\p{Script=Cyrillic}\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{N}\p{P}\u0020]+$/u.test(text)) {
      let prefix='';
      for (const ch of text) {
        show(ch,x+measure(prefix,face,size),hex(ch));
        prefix+=ch;
      }
    } else show(text,x,null);
  }
  const pending=[];
  function drawBand(offset,baseline,total) {
    let edge=left;
    for (let part=0;part<3;part++) {
      const label=areas[offset+part].replace(/\{(page|pages|sheet)\}/g,(_,key)=>
        key==='sheet'?options.sheetName:key==='pages'?String(total):String(pageIds.length+1));
      if (!label) continue;
      const width=measure(label,0,9);
      const x=left+(printable-width)*part/2;
      if (x<edge-0.01 || x+width>left+printable+0.01)
        throw new Error('Header or footer areas overlap. Shorten the text or choose wider paper.');
      draw(label,x,baseline,9,0,'0.15 0.21 0.19');
      edge=x+width+5;
    }
  }
  function finish() {
    // Count physical pages before substituting page-count fields. Keep
    // glyph banks with their own pages and apply range selection last.
    if (areas) {
      bytes+=stream.length;
      if (bytes>48*1024*1024 || pending.length>=1000)
        throw new Error('This PDF is too large. Select a smaller range.');
      pending.push({stream,runSet});
    } else emitPage();
  }
  function emitPage() {
    if (options.numbers!==false) draw('Page '+(pageIds.length+1),left,below+3,9,0,'0.3 0.35 0.33');
    const content=put('<< /Length '+stream.length+' >>\nstream\n'+stream+'endstream');
    bytes+=stream.length;
    if (bytes>48*1024*1024 || pageIds.length>=1000) throw new Error('This PDF is too large. Select a smaller range.');
    pageIds.push(put('<< /Type /Page /Parent 2 0 R /MediaBox [0 0 '+pageWidth+' '+pageHeight+
      '] /Resources << /Font << '+refs+' >> >> /Contents '+content+' 0 R >>'));
    if (runSet.banks.length) glyphsByPage.set(pageIds[pageIds.length-1],runSet.banks);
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
    const indices=widths.map((_,i)=>i);
    const titles=axes ? Number(table.dataset.titleColumns || 0) : 0;
    const shared=indices.slice(0,titles);
    const widthOf=list=>list.reduce((sum,i)=>sum+widths[i],0);
    // Keep a whole column together and repeat the leading title columns.
    // Find the largest width scale that stays inside the requested limit.
    function splitColumns(percent) {
      const room=printable*100/percent-widthOf(shared);
      if (room<0) return null;
      const parts=[shared.slice()];
      let space=room;
      for (let c=titles;c<columnCount;c++) {
        if (widths[c]>room) return null;
        if (widths[c]>space) {
          if (axes[0] && parts.length>=axes[0]) return null;
          parts.push(shared.slice());
          space=room;
        }
        parts[parts.length-1].push(c);
        space-=widths[c];
      }
      return parts;
    }
    let strips=[indices];
    if (axes) {
      let lo=10, hi=100;
      if (!splitColumns(lo)) throw new Error('Too many columns for these page limits. Use more pages or fewer headings.');
      while (lo<hi) {
        const mid=Math.ceil((lo+hi)/2);
        if (splitColumns(mid)) lo=mid;
        else hi=mid-1;
      }
      strips=splitColumns(lo);
    }
    const factor=printable/Math.max(...strips.map(widthOf));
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
    // Bound the physical page count without losing rows or splitting
    // headers. Use a single shrink factor for every row in this section.
    let ratio=1;
    if (fit) {
      const fits=percent=>{
        const available=(top-bottom-0.001)*100/percent-repeated;
        if (available<0) return false;
        let space=available, pages=1;
        for (const row of layout) {
          if (row.header) continue;
          if (row.height>available) return false;
          if (row.height>space) {
            if (++pages>fit) return false;
            space=available;
          }
          space-=row.height;
        }
        return true;
      };
      let lo=10, hi=100;
      if (!fits(lo)) throw new Error('This section needs more pages at 10%. Increase the page count or shorten the range.');
      while (lo<hi) {
        const mid=Math.ceil((lo+hi)/2);
        if (fits(mid)) lo=mid;
        else hi=mid-1;
      }
      ratio=lo/100;
      for (const row of layout) row.height*=ratio;
      repeated*=ratio;
    }
    const size=Number((fontSize*ratio).toFixed(3));
    function render(row,strip) {
      const h=row.height;
      let x=left;
      for (const col of strip) {
        const field=row.fields[col];
        const w=widths[col];
        const rect=[x,y-h,w,h].map(fixed).join(' ')+' re ';
        const fill=field.background || (row.header?'0.92 0.96 0.94':null);
        if (fill) stream+=fill+' rg '+rect+'f\n';
        if (options.grid!==false) stream+='0.76 0.8 0.78 RG 0.45 w '+rect+'S\n';
        for (let i=0;i<field.lines.length;i++) {
          const line=field.lines[i], available=Math.max(0,w-9-measure(line,field.face,size));
          const offset=field.align==='right'?available:field.align==='center'?available/2:0;
          draw(line,x+4+offset,y-(4+i*lineHeight)*ratio-size,size,field.face,field.foreground);
        }
        x+=w;
      }
      y-=h;
    }
    function pageFor(strip,rows) {
      runSet={refs:new Map(),banks:[]};
      stream='';
      if (measure(title,1,12)>printable) throw new Error('The sheet title is too long for this page. Use Print instead.');
      draw(title,left,pageHeight-above-12,12,1,'0.07 0.27 0.2');
      y=top;
      for (const row of headings) render(row,strip);
      for (const row of rows) render(row,strip);
      finish();
    }
    if (repeated>top-bottom) throw new Error('The headings are taller than the page. Change the repeating rows.');
    const headings=layout.filter(row=>row.header), blocks=[[]];
    let space=top-bottom-repeated;
    for (const row of layout) {
      if (row.header) continue;
      if (row.height+repeated>top-bottom) throw new Error('A row is taller than the PDF page. Use Print instead.');
      if (row.height>space) {blocks.push([]);space=top-bottom-repeated;}
      blocks[blocks.length-1].push(row);
      space-=row.height;
    }
    if (blocks.length*strips.length>1000) throw new Error('Export up to 1,000 PDF pages.');
    if (options.across) {
      for (const rows of blocks) for (const strip of strips) pageFor(strip,rows);
    } else {
      for (const strip of strips) for (const rows of blocks) pageFor(strip,rows);
    }
  }
  for (const page of pending) {
    stream=page.stream;
    runSet=page.runSet;
    bytes-=stream.length;
    if (header) drawBand(0,pageHeight-above-10,pending.length);
    if (footer) drawBand(3,below+3,pending.length);
    emitPage();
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
  for (const id of pageIds) {
    const pageRuns=glyphsByPage.get(id);
    if (!pageRuns) continue;
    const mappings=pageRuns.map(bank=>'/'+bank.name+' '+embedFont(bank)+' 0 R').join(' ');
    objects[id]=objects[id].replace('/Font << ','/Font << '+mappings+' ');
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

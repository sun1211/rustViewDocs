import { zipSync, strToU8 } from "fflate";

export function zip(files: Record<string, string | Uint8Array>): Uint8Array {
  const o: Record<string, Uint8Array> = {};
  for (const [k, v] of Object.entries(files)) o[k] = typeof v === "string" ? strToU8(v) : v;
  return zipSync(o);
}

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const NS_W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const rels = (items: [string, string, string, boolean?][]) =>
  `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target, ext]) => `<Relationship Id="${id}" Type="${REL}/${t}" Target="${target}"${ext ? ' TargetMode="External"' : ""}/>`).join("")}</Relationships>`;
const CT = `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`;

// 1x1 transparent PNG
export const PNG = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="), (c) => c.charCodeAt(0));

export function docx(opts: { paragraphs?: number } = {}): Uint8Array {
  // Body content, in order: heading with a bookmark, centred bold red text, hyperlinks (external + internal) with a footnote, a 2-item numbered list, a table, an inline picture, filler paragraphs, tracked changes
  const n = opts.paragraphs ?? 120;
  const body: string[] = [];
  body.push('<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="0" w:name="top"/><w:r><w:t>Quarterly Report</w:t></w:r></w:p>');
  body.push('<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="FF0000"/><w:sz w:val="32"/></w:rPr><w:t>Bold red centered</w:t></w:r></w:p>');
  body.push('<w:p><w:r><w:t xml:space="preserve">Visit </w:t></w:r><w:hyperlink r:id="rId9"><w:r><w:t>our site</w:t></w:r></w:hyperlink><w:r><w:t xml:space="preserve"> or </w:t></w:r><w:hyperlink w:anchor="top"><w:r><w:t>go to top</w:t></w:r></w:hyperlink><w:r><w:footnoteReference w:id="2"/></w:r></w:p>');
  body.push('<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>First item</w:t></w:r></w:p>');
  body.push('<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Second item</w:t></w:r></w:p>');
  body.push('<w:tbl><w:tblPr><w:tblBorders><w:top w:val="single"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w="2000"/><w:gridCol w="2000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Cell A</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:shd w:fill="DDEEFF"/></w:tcPr><w:p><w:r><w:t>Cell B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>');
  // Inline picture: extent in EMU (1270000 x 635000 = 100 x 50 pt) and a relationship to the PNG part
  body.push('<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1270000" cy="635000"/><a:graphic><a:graphicData><a:blip r:embed="rId8"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>');
  // Filler paragraphs force pagination
  for (let i = 0; i < n; i++) body.push(`<w:p><w:r><w:t>Paragraph ${i} lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.</w:t></w:r></w:p>`);
  body.push('<w:p><w:r><w:t>Deleted: </w:t></w:r><w:del><w:r><w:delText>SECRET</w:delText></w:r></w:del><w:ins><w:r><w:t>Inserted text</w:t></w:r></w:ins></w:p>');
  // Final section: US Letter, one-inch margins, with the default header and footer references
  body.push('<w:sectPr><w:headerReference w:type="default" r:id="rId20"/><w:footerReference w:type="default" r:id="rId21"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>');
  // Package parts: content types, relationships, document, styles (Heading 1 + defaults), numbering, media, header, footer, footnotes, core properties
  return zip({
    "[Content_Types].xml": CT,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/_rels/document.xml.rels": rels([["rId8", "image", "media/p.png"], ["rId9", "hyperlink", "https://example.com/", true], ["rId20", "header", "header1.xml"], ["rId21", "footer", "footer1.xml"], ["rId22", "footnotes", "footnotes.xml"]]),
    "word/header1.xml": `${X}<w:hdr ${NS_W}><w:p><w:r><w:t>Confidential header</w:t></w:r></w:p></w:hdr>`,
    "word/footer1.xml": `${X}<w:ftr ${NS_W}><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t xml:space="preserve">Page </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space="preserve"> of </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> NUMPAGES </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>`,
    "word/footnotes.xml": `${X}<w:footnotes ${NS_W}><w:footnote w:id="2"><w:p><w:r><w:t>Footnote body text</w:t></w:r></w:p></w:footnote></w:footnotes>`,
    "word/document.xml": `${X}<w:document ${NS_W}><w:body>${body.join("")}</w:body></w:document>`,
    "word/styles.xml": `${X}<w:styles ${NS_W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="240"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/></w:rPr></w:style></w:styles>`,
    "word/numbering.xml": `${X}<w:numbering ${NS_W}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>`,
    "word/media/p.png": PNG,
    "docProps/core.xml": `${X}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Q Report</dc:title><dc:creator>Ada</dc:creator></cp:coreProperties>`,
  });
}

export function xlsx(): Uint8Array {
  // Sheet 1 content: header row, values with formats, a formula with cached value, a boolean, an error and an inline string
  const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
  // Row 2 has a custom 30 pt height; styles 2-4 are currency, date (id 14) and percent (id 10)
  const rows = [
    '<row r="1"><c r="A1" t="s" s="1"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>2</v></c></row>',
    '<row r="2" ht="30" customHeight="1"><c r="A2" t="s"><v>3</v></c><c r="B2" s="2"><v>1234.5</v></c><c r="C2" s="3"><v>45000</v></c></row>',
    '<row r="3"><c r="A3" t="s"><v>4</v></c><c r="B3" s="2"><v>10</v></c><c r="C3" s="4"><v>0.256</v></c></row>',
    '<row r="4"><c r="A4" t="s"><v>5</v></c><c r="B4" s="2"><f>SUM(B2:B3)</f><v>1244.5</v></c><c r="C4" t="b"><v>1</v></c></row>',
    '<row r="5"><c r="A5" t="e"><v>#DIV/0!</v></c><c r="B5"><v>5</v></c><c r="C5" t="inlineStr"><is><t>inline</t></is></c></row>',
  ];
  // Package parts: workbook (two sheets, one hidden), shared strings, styles, worksheets, drawing with a chart and a picture
  // Package parts: presentation (3 slides), master, layout, theme, slides with their relationships, media
  return zip({
    "[Content_Types].xml": CT,
    "_rels/.rels": rels([["rId1", "officeDocument", "xl/workbook.xml"]]),
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Hidden" sheetId="2" state="hidden" r:id="rId2"/></sheets></workbook>`,
    "xl/_rels/workbook.xml.rels": rels([["rId1", "worksheet", "worksheets/sheet1.xml"], ["rId2", "worksheet", "worksheets/sheet2.xml"], ["rId3", "sharedStrings", "sharedStrings.xml"], ["rId4", "styles", "styles.xml"]]),
    "xl/sharedStrings.xml": `${X}<sst ${NS}><si><t>Name</t></si><si><t>Amount</t></si><si><t>Date</t></si><si><r><t>Al</t></r><r><t>pha</t></r></si><si><t>Beta</t></si><si><t>Total</t></si></sst>`,
    "xl/styles.xml": `${X}<styleSheet ${NS}><numFmts count="1"><numFmt numFmtId="164" formatCode="&quot;$&quot;#,##0.00"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="12"/><color rgb="FFFF0000"/><name val="Arial"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/></patternFill></fill></fills><borders count="1"><border/></borders><cellXfs count="5"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/><xf numFmtId="10" fontId="0" fillId="0" borderId="0"/></cellXfs><dxfs count="1"><dxf><font><color rgb="FF9C0006"/></font><fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf></dxfs></styleSheet>`,
    "xl/worksheets/sheet1.xml": `${X}<worksheet ${NS}><sheetViews><sheetView showGridLines="0"><pane xSplit="1" ySplit="1" state="frozen"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="20" customWidth="1"/></cols><sheetData>${rows.join("")}</sheetData><mergeCells count="1"><mergeCell ref="A6:B7"/></mergeCells><conditionalFormatting sqref="B2:B3"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>100</formula></cfRule></conditionalFormatting><conditionalFormatting sqref="C2:C3"><cfRule type="colorScale" priority="2"><colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FFFFFFFF"/><color rgb="FF00FF00"/></colorScale></cfRule></conditionalFormatting><hyperlinks><hyperlink ref="A3" r:id="rId1"/><hyperlink ref="A4" location="Hidden!A1"/></hyperlinks><drawing r:id="rId2"/><extLst><ext><x14:sparklineGroups xmlns:x14="x"><x14:sparklineGroup type="column"><x14:colorSeries rgb="FF00AA00"/><x14:sparklines><x14:sparkline><xm:f xmlns:xm="m">Data!B2:B3</xm:f><xm:sqref xmlns:xm="m">D2</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst></worksheet>`,
    "xl/worksheets/_rels/sheet1.xml.rels": rels([["rId1", "hyperlink", "https://example.com/x", true], ["rId2", "drawing", "../drawings/drawing1.xml"]]),
    "xl/drawings/drawing1.xml": `${X}<xdr:wsDr xmlns:xdr="d" xmlns:a="a" xmlns:c="c" xmlns:r="r"><xdr:twoCellAnchor><xdr:from><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>9</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>10</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame></xdr:twoCellAnchor><xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>10</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="952500" cy="476250"/><xdr:pic><xdr:blipFill><a:blip r:embed="rId2"/></xdr:blipFill></xdr:pic></xdr:oneCellAnchor></xdr:wsDr>`,
    "xl/drawings/_rels/drawing1.xml.rels": rels([["rId1", "chart", "../charts/chart1.xml"], ["rId2", "image", "../media/i.png"]]),
    "xl/media/i.png": PNG,
    "xl/charts/chart1.xml": `${X}<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Amount</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Alpha</c:v></c:pt><c:pt idx="1"><c:v>Beta</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>1234.5</c:v></c:pt><c:pt idx="1"><c:v>10</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart></c:plotArea><c:legend><c:legendPos val="b"/></c:legend></c:chart></c:chartSpace>`,
    "xl/worksheets/sheet2.xml": `${X}<worksheet ${NS}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>secret sheet</t></is></c></row></sheetData></worksheet>`,
  });
}

export function pptx(): Uint8Array {
  const NS = 'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"';
  // Theme with distinct major (Georgia) and minor (Verdana) fonts so inheritance is observable
  const theme = `${X}<a:theme ${NS}><a:themeElements><a:clrScheme name="t"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2><a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4><a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="f"><a:majorFont><a:latin typeface="Georgia"/></a:majorFont><a:minorFont><a:latin typeface="Verdana"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>`;
  // Master: grey background, title and body placeholders with positions, an accent bar, and text styles (40 pt bold centred titles, bulleted 28 pt body)
  const master = `${X}<p:sldMaster ${NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="F0F0F0"/></a:solidFill></p:bgPr></p:bg><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="609600" y="274320"/><a:ext cx="7924800" cy="1143000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Master title</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="609600" y="1600200"/><a:ext cx="7924800" cy="4525963"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Master body</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="9" name="Bar"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="6500000"/><a:ext cx="9144000" cy="358000"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr></p:sp></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4000" b="1"><a:solidFill><a:schemeClr val="tx2"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr marL="342900" indent="-342900"><a:buChar char="•"/><a:defRPr sz="2800"><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"/></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>`;
  // Layout: a title placeholder with no geometry of its own (it inherits the master's)
  const layout = `${X}<p:sldLayout ${NS}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Click</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sldLayout>`;
  // Slide 1: placeholders with no geometry (inherited), a hyperlink, an oval with text, a picture, two click animations and a fade transition
  const slide1 = `${X}<p:sld ${NS}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="T"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Welcome to ViewDocs</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="B"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>First bullet</a:t></a:r></a:p><a:p><a:r><a:rPr><a:hlinkClick r:id="rId9"/></a:rPr><a:t>A link</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="4" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1000000" y="5000000"/><a:ext cx="2000000" cy="800000"/></a:xfrm><a:prstGeom prst="ellipse"/><a:solidFill><a:srgbClr val="FF8800"/></a:solidFill></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="2000"/><a:t>Oval text</a:t></a:r></a:p></p:txBody></p:sp><p:pic><p:nvPicPr><p:cNvPr id="5" name="Pic"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId8"/></p:blipFill><p:spPr><a:xfrm><a:off x="5000000" y="5000000"/><a:ext cx="1000000" cy="1000000"/></a:xfrm></p:spPr></p:pic></p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="10" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="101" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="102" presetID="10" presetClass="entr" presetSubtype="4" fill="hold" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:animEffect><p:cBhvr><p:cTn id="103" dur="500"/><p:tgtEl><p:spTgt spid="4"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par><p:par><p:cTn id="20" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="201" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="202" presetID="2" presetClass="entr" presetSubtype="4" fill="hold" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:animEffect><p:cBhvr><p:cTn id="203" dur="500"/><p:tgtEl><p:spTgt spid="5"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing><p:transition spd="med" advTm="3000"><p:fade/></p:transition></p:sld>`;
  // Slide 2: hidden from the slide show
  const slide2 = `${X}<p:sld ${NS} show="0"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="T"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Hidden slide</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>`;
  // Slide 3: a 2x2 table
  const slide3 = `${X}<p:sld ${NS}><p:cSld><p:spTree><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="Tbl"/></p:nvGraphicFramePr><p:xfrm><a:off x="500000" y="1500000"/><a:ext cx="6000000" cy="1000000"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr firstRow="1" bandRow="1"/><a:tblGrid><a:gridCol w="3000000"/><a:gridCol w="3000000"/></a:tblGrid><a:tr h="500000"><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>H1</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>H2</a:t></a:r></a:p></a:txBody></a:tc></a:tr><a:tr h="500000"><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>r1c1</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>r1c2</a:t></a:r></a:p></a:txBody></a:tc></a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="Chart"/></p:nvGraphicFramePr><p:xfrm><a:off x="500000" y="3000000"/><a:ext cx="4000000" cy="2500000"/></p:xfrm><a:graphic><a:graphicData><c:chart xmlns:c="c" r:id="rId2"/></a:graphicData></a:graphic></p:graphicFrame><p:pic><p:nvPicPr><p:cNvPr id="4" name="Video"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId3"/></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed="rId4"/><a:srcRect l="10000" r="10000"/></p:blipFill><p:spPr><a:xfrm><a:off x="5000000" y="3000000"/><a:ext cx="2000000" cy="1500000"/></a:xfrm></p:spPr></p:pic></p:spTree></p:cSld></p:sld>`;
  return zip({
    "[Content_Types].xml": CT,
    "_rels/.rels": rels([["rId1", "officeDocument", "ppt/presentation.xml"]]),
    "ppt/presentation.xml": `${X}<p:presentation ${NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/><p:sldId id="258" r:id="rId4"/></p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/></p:presentation>`,
    "ppt/_rels/presentation.xml.rels": rels([["rId1", "slideMaster", "slideMasters/slideMaster1.xml"], ["rId2", "slide", "slides/slide1.xml"], ["rId3", "slide", "slides/slide2.xml"], ["rId4", "slide", "slides/slide3.xml"], ["rId5", "commentAuthors", "commentAuthors.xml"]]),
    "ppt/slideMasters/slideMaster1.xml": master,
    "ppt/slideMasters/_rels/slideMaster1.xml.rels": rels([["rId1", "theme", "../theme/theme1.xml"], ["rId2", "slideLayout", "../slideLayouts/slideLayout1.xml"]]),
    "ppt/slideLayouts/slideLayout1.xml": layout,
    "ppt/slideLayouts/_rels/slideLayout1.xml.rels": rels([["rId1", "slideMaster", "../slideMasters/slideMaster1.xml"]]),
    "ppt/theme/theme1.xml": theme,
    "ppt/slides/slide1.xml": slide1,
    "ppt/slides/_rels/slide1.xml.rels": rels([["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"], ["rId8", "image", "../media/p.png"], ["rId9", "hyperlink", "https://example.org/", true], ["rId10", "comments", "../comments/comment1.xml"]]),
    "ppt/comments/comment1.xml": `${X}<p:cmLst ${NS}><p:cm authorId="0"><p:text>Check this slide</p:text></p:cm></p:cmLst>`,
    "ppt/commentAuthors.xml": `${X}<p:cmAuthorLst ${NS}><p:cmAuthor id="0" name="Reviewer"/></p:cmAuthorLst>`,
    "ppt/slides/slide2.xml": slide2,
    "ppt/slides/_rels/slide2.xml.rels": rels([["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"]]),
    "ppt/slides/slide3.xml": slide3,
    "ppt/slides/_rels/slide3.xml.rels": rels([["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"], ["rId2", "chart", "../charts/chart1.xml"], ["rId3", "video", "../media/v.mp4"], ["rId4", "image", "../media/p.png"]]),
    "ppt/charts/chart1.xml": `${X}<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Deck chart</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:pieChart><c:ser><c:val><c:numRef><c:numCache><c:ptCount val="3"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:pieChart></c:plotArea></c:chart></c:chartSpace>`,
    "ppt/media/v.mp4": new Uint8Array([0, 0, 0, 24, 102, 116, 121, 112]),
    "ppt/media/p.png": PNG,
  });
}

/** A .docx exercising review markup, fields, tab leaders, borders, columns, endnotes, floats and header rows. */
export function docxFeatures(): Uint8Array {
  // Tiny WordprocessingML builders for paragraphs, runs and a 70-row table
  const p = (inner: string, ppr = ""): string => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ""}${inner}</w:p>`;
  const r = (t: string, rpr = ""): string => `<w:r>${rpr ? `<w:rPr>${rpr}</w:rPr>` : ""}<w:t xml:space="preserve">${t}</w:t></w:r>`;
  const rows = Array.from({ length: 70 }, (_, i) => `<w:tr><w:tc><w:p>${r(`row ${i}`)}</w:p></w:tc><w:tc><w:p>${r(`value ${i}`)}</w:p></w:tc></w:tr>`).join("");
  const body = [
    // Right tab with dot leader, bordered paragraph, tracked changes with a comment, a DATE field
    p(r("Chapter") + "<w:r><w:tab/></w:r>" + r("7"), '<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9000"/></w:tabs>'),
    p(r("Bordered paragraph"), '<w:pBdr><w:top w:val="single" w:sz="8" w:color="FF0000"/><w:bottom w:val="single" w:sz="8" w:color="FF0000"/></w:pBdr>'),
    p(r("Kept ") + '<w:ins w:id="1" w:author="A"><w:r><w:t>inserted</w:t></w:r></w:ins>' + '<w:del w:id="2" w:author="A"><w:r><w:delText>removed</w:delText></w:r></w:del>' + '<w:commentRangeStart w:id="0"/>' + r("commented") + '<w:commentRangeEnd w:id="0"/>'),
    p('<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> DATE \\@ "yyyy" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>' + r("2026") + '<w:r><w:fldChar w:fldCharType="end"/></w:r>'),
    // An endnote, a page-anchored floating picture, the long table, then a two-column section
    p(r("Endnote here") + '<w:r><w:endnoteReference w:id="1"/></w:r>'),
    p('<w:r><w:drawing><wp:anchor behindDoc="0"><wp:positionH relativeFrom="page"><wp:posOffset>5080000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>635000</wp:posOffset></wp:positionV><wp:extent cx="635000" cy="635000"/><wp:wrapSquare/><a:graphic><a:graphicData><a:blip r:embed="rId8"/></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>' + r("Anchor paragraph")),
    `<w:tbl><w:tblPr><w:tblBorders><w:top w:val="single"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w="3000"/><w:gridCol w="3000"/></w:tblGrid><w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:p>${r("HEADER A")}</w:p></w:tc><w:tc><w:p>${r("HEADER B")}</w:p></w:tc></w:tr>${rows}</w:tbl>`,
    p(r("Two column section"), '<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>'),
    ...Array.from({ length: 80 }, (_, i) => p(r(`Column text ${i} lorem ipsum dolor sit amet.`))),
    '<w:sectPr><w:type w:val="nextPage"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/><w:cols w:num="2" w:space="720"/></w:sectPr>',
  ].join("");
  // The package: document, comments, endnotes and the picture
  return zip({
    "[Content_Types].xml": CT,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/_rels/document.xml.rels": rels([["rId8", "image", "media/p.png"], ["rId30", "comments", "comments.xml"], ["rId31", "endnotes", "endnotes.xml"]]),
    "word/document.xml": `${X}<w:document ${NS_W}><w:body>${body}</w:body></w:document>`,
    "word/comments.xml": `${X}<w:comments ${NS_W}><w:comment w:id="0" w:author="Reviewer"><w:p><w:r><w:t>Please check</w:t></w:r></w:p></w:comment></w:comments>`,
    "word/endnotes.xml": `${X}<w:endnotes ${NS_W}><w:endnote w:id="1"><w:p><w:r><w:t>Endnote body</w:t></w:r></w:p></w:endnote></w:endnotes>`,
    "word/media/p.png": PNG,
  });
}

/** An .xlsx with icon sets, expression rules, a table, an auto-filter, outline levels, shared formulas and names. */
export function xlsxFeatures(): Uint8Array {
  // Workbook namespaces shared by every part
  const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
  // Column A: 10..50; column B: =A*2 as a shared formula with stale cached values (0)
  // Rows 5-6 are grouped and hidden; column B holds shared formulas
  const rows = [1, 2, 3, 4, 5].map((i) => `<row r="${i + 1}" ${i >= 4 ? 'outlineLevel="1" hidden="1"' : ""}><c r="A${i + 1}"><v>${i * 10}</v></c><c r="B${i + 1}">${i === 1 ? '<f t="shared" ref="B2:B6" si="0">A2*2</f>' : '<f t="shared" si="0"/>'}<v>0</v></c></row>`).join("");
  const sheet = `${X}<worksheet ${NS}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Qty</t></is></c><c r="B1" t="inlineStr"><is><t>Double</t></is></c><c r="C1"><f>SUM(Data)</f><v>0</v></c><c r="D1"><f>VLOOKUP(30,A2:B6,2,FALSE)</f><v>0</v></c><c r="E1"><f>TEXT(DATE(2024,2,29),"yyyy-mm-dd")</f><v>0</v></c></row>${rows}</sheetData><autoFilter ref="A1:B6"/><conditionalFormatting sqref="A2:A6"><cfRule type="iconSet" priority="1"><iconSet iconSet="3Arrows"><cfvo type="percent" val="0"/><cfvo type="percent" val="33"/><cfvo type="percent" val="67"/></iconSet></cfRule></conditionalFormatting><conditionalFormatting sqref="A2:A6"><cfRule type="expression" dxfId="0" priority="2"><formula>MOD(A2,20)=0</formula></cfRule></conditionalFormatting><tableParts count="1"><tablePart r:id="rId1"/></tableParts></worksheet>`;
  return zip({
    "[Content_Types].xml": CT,
    "_rels/.rels": rels([["rId1", "officeDocument", "xl/workbook.xml"]]),
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets><sheet name="Calc" sheetId="1" r:id="rId1"/></sheets><definedNames><definedName name="Data">Calc!$A$2:$A$6</definedName></definedNames></workbook>`,
    "xl/_rels/workbook.xml.rels": rels([["rId1", "worksheet", "worksheets/sheet1.xml"], ["rId4", "styles", "styles.xml"]]),
    "xl/styles.xml": `${X}<styleSheet ${NS}><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellXfs><dxfs count="1"><dxf><font><b/></font></dxf></dxfs></styleSheet>`,
    "xl/worksheets/sheet1.xml": sheet,
    "xl/worksheets/_rels/sheet1.xml.rels": rels([["rId1", "table", "../tables/table1.xml"]]),
    "xl/tables/table1.xml": `${X}<table ${NS} id="1" name="Table1" displayName="Quantities" ref="A1:B6" headerRowCount="1"><tableStyleInfo name="TableStyleMedium2"/></table>`,
  });
}

/** A minimal .docx around the given body XML (paragraphs and tables). */
export function docxBody(body: string, sectExtra = ""): Uint8Array {
  // Minimal docx around the given body XML on US Letter pages
  return zip({
    "[Content_Types].xml": CT,
    "_rels/.rels": rels([["rId1", "officeDocument", "word/document.xml"]]),
    "word/document.xml": `${X}<w:document ${NS_W}><w:body>${body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>${sectExtra}</w:sectPr></w:body></w:document>`,
  });
}

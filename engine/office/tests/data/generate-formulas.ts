// Records what v1.0's formula engine gives for the formulas below (`formulas.json`, read by `tests/formula.rs`).
// Run in a checkout of v1.0 with its packages built: `npx vite-node <this file> <out.json>`, with VIEWDOCS_SRC set to it.
import { writeFileSync } from "node:fs";
import { join } from "node:path";

const src = join(process.env.VIEWDOCS_SRC!, "packages/engine-ts/src/sheet");
const { parseFormula } = await import(join(src, "formula/ast.ts"));
const { evaluate, scalar, guard, rawToScalar } = await import(join(src, "formula/eval.ts"));
const { FErr } = await import(join(src, "formula/value.ts"));
const { FUNCTIONS } = await import(join(src, "formula/functions.ts"));
const { emptySheet, setCell, BASE_STYLE } = await import(join(src, "model.ts"));

// The workbook of the ported cases
const sheet = emptySheet("S");
["apple", "banana", "cherry", "date", "elder"].forEach((v, i) => { setCell(sheet, i, 0, { raw: { t: "n", v: i + 1 }, style: 0 }); setCell(sheet, i, 1, { raw: { t: "s", v }, style: 0 }); });
const wb = { sheets: [{ meta: { name: "S", visibility: "visible" }, model: sheet }], styles: [BASE_STYLE], names: new Map([["fruit", "S!$B$1:$B$5"]]), date1904: false, warnings: new Map(), sourceFormat: "xlsx" };
const ctx = { wb, sheet: "S", row: 9, col: 9, fns: FUNCTIONS, now: () => Date.UTC(2026, 10, 1, 12), cell: (s: string, r: number, c: number) => { const x = s.toLowerCase() !== "s" ? undefined : sheet.rows.get(r)?.get(c); return x ? rawToScalar(x.raw) : undefined; } };

const M = "{1,2,3;4,5,6;7,8,9}", X = '{1,"a",TRUE;2,"B",FALSE;3,"",TRUE}';
const formulas: string[] = [
  // Coercion and operators
  '"5%"+0', '"1e2"*1', '" 7 "+1', '"abc"+1', '"0x10"+0', '""+1', "TRUE+1", "K1+1", 'K1&"x"', "1.1+2.2&\"\"", "1/3&\"\"", "1E+21&\"\"", "TRUE&\"\"", "2^0.5", "(-8)^(1/3)", "0^0", "-3%", "--4", "+\"3\"", "5%%",
  '"a"="A"', '"a"<"B"', "1<\"a\"", "\"z\"<TRUE", "K1=0", 'K1=""', "K1=FALSE", "#N/A+1", "1+#REF!", "#N/A=1", "1<>1", "2>=2", "1<=0", "A1:A5+1", "SUM(A1:A5*{1,2})", "SUM(A1:A5^2)", "SUM({1,2}+{10;20;30})", "A1:B2", "XFE1", "Nope!A1", "nothing", "SUM(1/0,2)", "S!A3", "s!A3", "A:A", "1:1",
  // Mathematics
  ...["SUM(A1:B5)", "SUM(A1:A3,10,\"5\",TRUE)", "SUM(\"x\")", "PRODUCT(A1:A5)", "PRODUCT(K1:K3)", "SUMSQ(3,4)", "SUMPRODUCT(A1:A5,A1:A5)", `SUMPRODUCT(${X},${X})`, "SUMPRODUCT(A1:A5,A1:A3)"],
  ...["\">2\"", "\"<>3\"", "3", "\"=3\"", "\"<=2\"", "\"\"", "\"<>\"", "\"a*\"", "TRUE"].flatMap((k) => [`SUMIF(A1:A5,${k})`, `COUNTIF(A1:B6,${k})`]),
  'COUNTIF(B1:B5,"b?nana")', 'COUNTIF({"a*","ab","a~"},"a~*")', 'COUNTIF({"a?","ab"},"a~?")', 'COUNTIF(B1:B5,"<>*e*")', 'COUNTIF(B1:B5,">b")', 'COUNTIF(B1:B5,"APPLE")', 'COUNTIF({"5",5},5)', 'COUNTIF({"5",5},"5")', 'COUNTIF(K1:K3,0)',
  'SUMIFS(A1:A5,A1:A5,">1",B1:B5,"*e*")', 'COUNTIFS(A1:A5,">1",B1:B5,"<>date")', "COUNTIFS(A1:A5)", 'AVERAGEIF(A1:A5,">2")', 'AVERAGEIF(A1:A5,">9")', 'AVERAGEIF(B1:B5,"*a*",A1:A5)', 'AVERAGEIFS(A1:A5,A1:A5,"<4")', 'MAXIFS(A1:A5,B1:B5,"*a*")', 'MINIFS(A1:A5,A1:A5,">2")', 'MAXIFS(A1:A5,A1:A5,">20")',
  ...["-2.5", "2.5", "0", "-0.4"].flatMap((n) => ["ABS", "SIGN", "INT", "TRUNC", "EVEN", "ODD", "EXP", "SIN", "COS", "TAN", "ATAN", "DEGREES", "RADIANS", "SQRT", "LN", "LOG10", "ASIN", "ACOS", "ISEVEN", "ISODD"].map((f) => `${f}(${n})`)),
  ...["ROUND", "ROUNDUP", "ROUNDDOWN", "TRUNC"].flatMap((f) => ["1234.5678,2", "1234.5678,-2", "-1.005,2", "0.5,0", "2.5,0", "-2.5,0", "1E+22,1", "1E-9,3", "1.45,1"].map((x) => `${f}(${x})`)),
  "ROUND(2.4999999995,0)", "ROUNDUP(2.0000000005,0)", "ROUNDDOWN(2.9999999995,0)", "MROUND(10,3)", "MROUND(-10,-3)", "MROUND(5,-2)", "MROUND(5,0)", "MROUND(1.3,0.2)", "CEILING(2.5,1)", "CEILING(-2.5,-2)", "CEILING(1.5,0.1)", "CEILING(4,0)", "CEILING(2.1)", "CEILING.MATH(-5.5,2)", "CEILING.MATH(5.5)", "FLOOR(2.5,1)", "FLOOR(-2.5,-2)", "FLOOR(1.58,0.1)", "FLOOR(4,0)", "FLOOR.MATH(-5.5,2)", "FLOOR.MATH(5.5)",
  "MOD(7,-3)", "MOD(7,0)", "MOD(5.5,2)", "QUOTIENT(-7,2)", "QUOTIENT(1,0)", "POWER(2,10)", "POWER(-1,0.5)", "POWER(10,400)", "LOG(8,2)", "LOG(100)", "LOG(5,1)", "PI()", "ATAN2(1,2)", "ATAN2(0,0)", "FACT(5)", "FACT(0)", "FACT(170)", "FACT(171)", "FACT(-1)", "GCD(12,18,30)", "GCD(5,0)", "LCM(4,6,10)", "LCM(3,0)", "RANDBETWEEN(3,3)", "RANDBETWEEN(4,3)",
  // Statistics
  ...["AVERAGE", "AVERAGEA", "MIN", "MAX", "MINA", "MAXA", "COUNT", "COUNTA", "COUNTBLANK", "MEDIAN", "MODE", "STDEV", "STDEVP", "STDEV.S", "STDEV.P", "VAR", "VARP", "VAR.S", "VAR.P"].flatMap((f) => [`${f}(A1:B6)`, `${f}(${X})`, `${f}(K1:K2)`]),
  "AVERAGE(\"x\")", "MODE({3,1,3,1,2})", "MODE.SNGL({1,2,2})", "MEDIAN({5,1,3,2})", "VAR(1)", "LARGE(A1:A5,0)", "LARGE(A1:A5,6)", "SMALL(A1:A5,2)", "SMALL({3,1,2},1.9)", "RANK(2,A1:A5)", "RANK(2,A1:A5,1)", "RANK(9,A1:A5)", "RANK.EQ(5,A1:A5)", "PERCENTILE(A1:A5,0.3)", "PERCENTILE(A1:A5,1)", "PERCENTILE.INC(A1:A5,2)", "QUARTILE(A1:A5,1)", "QUARTILE(A1:A5,5)",
  // Logic and information
  "IF(1,2)", "IF(0,2)", "IF(0,2,)", "IF(\"x\",1,2)", "IF(1/0,1,2)", "IFS(FALSE,1,TRUE,2)", "IFS(FALSE,1)", "IFERROR(5,1)", "IFERROR(#N/A,)", "IFNA(#N/A,3)", "IFNA(1/0,3)", "AND(TRUE,FALSE)", "AND(\"x\",TRUE)", "AND(K1)", "AND(FALSE,1/0)", "AND(TRUE,1/0)", "OR(FALSE,1)", "OR(K1,\"a\")", "OR(TRUE,1/0)", "XOR(TRUE,TRUE,TRUE)", "XOR(1,1)", "NOT(0)", "NOT(\"TRUE\")", "TRUE()", "FALSE()",
  'SWITCH(2,1,"a",2,"b")', 'SWITCH(9,1,"a","z")', 'SWITCH(9,1,"a")', 'CHOOSE(2,"a","b")', 'CHOOSE(3,"a","b")', "CHOOSE(0,1)", "SUM(CHOOSE(1,A1:A3,2))",
  ...["ISBLANK", "ISNUMBER", "ISTEXT", "ISNONTEXT", "ISLOGICAL", "ISERROR", "ISERR", "ISNA", "N", "T"].flatMap((f) => ["1", '"a"', "TRUE", "K1", "1/0", "#N/A"].map((x) => `${f}(${x})`)), "NA()",
  // Text
  'CONCATENATE("a",1,TRUE)', "CONCAT(A1:B2)", 'TEXTJOIN(",",TRUE,"a","","b")', 'TEXTJOIN("-",FALSE,"a","","b")', 'TEXTJOIN(",",TRUE,B1:B5)', 'LEN("h\u00e9\u{1f600}")', 'LEFT("abc")', 'LEFT("abc",9)', 'LEFT("abc",-1)', 'LEFT("abc",1.9)', 'RIGHT("abc")', 'RIGHT("abc",0)', 'RIGHT("abc",2)', 'RIGHT("abc",0.5)', 'RIGHT("abc",9)', 'MID("abcdef",2,3)', 'MID("abc",0,1)', 'MID("abc",5,1)', 'MID("abc",1,-1)', 'UPPER("a\u00dfc")', 'LOWER("ABC")', 'PROPER("o\'neil mc-donald 2nd \u00e9tude")', 'TRIM("  a   b ")', 'CLEAN("a"&CHAR(7)&"b")',
  'SUBSTITUTE("aaa","a","b")', 'SUBSTITUTE("aaa","a","b",2)', 'SUBSTITUTE("aaa","","b")', 'SUBSTITUTE("aaa","a","b",9)', 'REPLACE("abcdef",2,3,"X")', 'REPLACE("abc",0,1,"X")', 'REPLACE("abc",9,1,"X")', 'FIND("b","abcb")', 'FIND("b","abcb",3)', 'FIND("B","abc")', 'FIND("","abc")', 'FIND("","abc",9)', 'FIND("a","abc",-4)', 'SEARCH("B","abc")', 'SEARCH("b*d","abcd")', 'SEARCH("?c","abcd",2)', 'SEARCH("x","abc")', 'SEARCH("(","a(b")', 'SEARCH("","abc")', 'SEARCH("a*c","a"&CHAR(10)&"c")', 'SEARCH("*c","ab"&CHAR(10)&"xc")', 'SEARCH("c","abcabc",4)', 'REPT("ab",3)', 'REPT("ab",-1)', 'REPT("ab",20000)', 'REPT("",9999999)', 'EXACT("a","A")', 'EXACT("a","a")', "CHAR(65)", "CHAR(0)", "CHAR(233)", "CHAR(256)", 'CODE("A")', 'CODE("")', "UNICHAR(128512)", "UNICHAR(0)", 'UNICODE("\u{1f600}")', 'VALUE("12.5")', 'VALUE("1,000")', 'VALUE("50%")',
  'TEXT(0.256,"0.0%")', 'TEXT(45000,"yyyy-mm-dd")', 'TEXT("abc","0")', 'TEXT(TRUE,"0")', 'TEXT(-5,"0;(0)")', 'TEXT(1234.5,"")', "FIXED(1234567.891)", "FIXED(1234567.891,1,TRUE)", "FIXED(-1234.5,0)", "FIXED(1234.56789,5)", "FIXED(1234567,-3)", "FIXED(999.999,2)", "FIXED(0.5,3)",
  // Lookup and reference
  "VLOOKUP(3,A1:B5,2,FALSE)", "VLOOKUP(3.5,A1:B5,2)", "VLOOKUP(0,A1:B5,2)", "VLOOKUP(3,A1:B5,3)", "VLOOKUP(3,A1:B5,0)", 'VLOOKUP("c*",B1:B5,1,FALSE)', "HLOOKUP(2,{1,2,3;\"a\",\"b\",\"c\"},2,FALSE)", "HLOOKUP(2.5,{1,2,3;\"a\",\"b\",\"c\"},2)", "HLOOKUP(2,{1,2,3},2)", "MATCH(3,A1:A5)", "MATCH(3.5,A1:A5,1)", "MATCH(2,{5,4,3,2,1},-1)", "MATCH(9,A1:A5,0)", 'MATCH("d*",B1:B5,0)', "MATCH(0,A1:A5)", "MATCH(1/0,A1:A5)", "XLOOKUP(3,A1:A5,B1:B5)", 'XLOOKUP(9,A1:A5,B1:B5,"none")', "XLOOKUP(9,A1:A5,B1:B5)", "XLOOKUP(3.5,A1:A5,B1:B5,,1)", "XLOOKUP(3.5,A1:A5,B1:B5,,-1)", "XLOOKUP(2,{1,2,3},{\"a\",\"b\",\"c\"})", "LOOKUP(3.2,A1:A5,B1:B5)", "LOOKUP(3.2,A1:A5)", "LOOKUP(0,A1:A5)",
  "INDEX(A1:B5,2,2)", "INDEX(A1:B5,6,1)", "INDEX(A1:A5,3)", "SUM(INDEX(A1:B5,0,1))", "COUNTA(INDEX(A1:B5,2,0))", "COUNTA(INDEX(A1:B5,0,0))", `INDEX(${M},2,3)`, `INDEX(${M},4,1)`, "INDEX({1,2,3},2)", "INDEX({1;2;3},2)", `INDEX(${M},2)`, "INDEX(A1:C5,1,3)", "INDEX(A1:B5,-1,1)", "INDEX(5,1)", "INDEX(5,2)", "ROW()", "COLUMN()", "ROW(B3:C4)", "COLUMN(B3:C4)", "ROW(A1)", "ROWS(A1:B5)", "COLUMNS(A1:B5)", `ROWS(${M})`, `COLUMNS(${M})`, "ROWS(5)", "COLUMNS(5)", "ROWS(A:A)",
  "SUM(OFFSET(A1:A1,1,0,2,1))", "SUM(OFFSET(A1:A2,2,0))", "OFFSET(A1:A1,-1,0)", "OFFSET(A1,1,0)", "SUM(OFFSET(A1:A1,0,0,0,1))", "SUM(OFFSET(A1:A1,0,0,1000000,1))", 'INDIRECT("A3")', 'INDIRECT("$A$3")', 'INDIRECT("S!A3")', "INDIRECT(\"'S'!A3\")", 'INDIRECT("Nope!A3")', 'INDIRECT("zz")', "ADDRESS(2,28)", "ADDRESS(2,28,2)", "ADDRESS(2,28,3)", "ADDRESS(2,28,4)", "ADDRESS(1,16384)", "ADDRESS(0,1)", "SUM(TRANSPOSE(A1:A5)*{1,2,3,4,5})", `INDEX(TRANSPOSE(${M}),1,3)`,
  // Dates
  "DATE(1900,2,28)", "DATE(1900,2,29)", "DATE(1900,3,1)", "DATE(24,1,1)", "DATE(2024,0,0)", "DATE(2024,14,-5)", "DATE(2024.9,1.9,1.9)", "TIME(6,30,0)", "TIME(25,0,0)", "NOW()", "TODAY()", ...["0", "1", "59", "60", "61", "45350.75", "45350.999999", "-1"].flatMap((d) => ["YEAR", "MONTH", "DAY", "HOUR", "MINUTE", "SECOND", "WEEKDAY", "WEEKNUM"].map((f) => `${f}(${d})`)),
  "WEEKDAY(45350,2)", "WEEKDAY(45350,3)", "WEEKDAY(45347,2)", "EDATE(DATE(2024,1,31),1)", "EDATE(DATE(2024,3,31),-13)", "EOMONTH(DATE(2023,11,5),3)", "DAYS(45350.9,45340.1)", ...["D", "M", "Y", "YM", "MD", "YD", "Q"].flatMap((u) => [`DATEDIF(DATE(2020,5,31),DATE(2024,3,1),"${u}")`, `DATEDIF(DATE(2020,1,15),DATE(2021,1,14),"${u}")`]), 'DATEDIF(DATE(2020,1,15),DATE(2021,3,15),"M")', 'DATEDIF(DATE(2020,1,15),DATE(2021,1,15),"Y")', "DATEDIF(5,1,\"D\")", 'DATEVALUE("2024-01-31")', 'DATEVALUE("1/31/2024")', 'DATEVALUE("Jan 31, 2024")', 'DATEVALUE("31 January 2024")', 'DATEVALUE("2024/2/3")', 'DATEVALUE("junk")',
  // Finance
  "PMT(0.05/12,360,200000)", "PMT(0.05,10,1000,500,1)", "PMT(0.1,0,1)", "FV(0.05,10,-100)", "FV(0,10,-100,-50)", "FV(0.05,10,-100,-1000,1)", "PV(0.05,10,-100)", "PV(0,10,-100)", "PV(0.05,10,-100,500,1)", "NPV(0.1,{-100,60,60})", "NPV(0.1,A1:A5)", "NPER(0.01,-100,1000)", "NPER(0,-100,1000)", "NPER(0,0,1)", "NPER(0.1,-1,1000)",
];
const out = formulas.map((f) => {
  const v = guard(() => scalar(ctx, evaluate(parseFormula(f), ctx)));
  // As recalculation stores it, but for a blank
  const result = v === undefined ? {} : v instanceof FErr ? { e: v.code } : typeof v === "number" ? (Number.isFinite(v) ? { n: v } : { e: "#NUM!" }) : typeof v === "boolean" ? { b: v } : { s: v };
  return [f, result];
});
writeFileSync(process.argv[2]!, `[\n${out.map((x) => JSON.stringify(x)).join(",\n")}\n]\n`);
console.log(`recorded ${out.length} formulas`);

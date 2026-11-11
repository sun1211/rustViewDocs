// A small labelled set for search quality (research §8): passages of three invented documents and queries with the
// passage that answers each. Written by hand for this project, no real data. Queries mix exact words, typos, partial
// words, identifiers and phrases, because that is what a viewer's users type.

/** One passage of the fixture corpus. */
export interface FixturePassage {
  readonly label: string;
  readonly doc: "lease.docx" | "budget.xlsx" | "roadmap.pptx";
  readonly text: string;
}

/** A query and the labels of the passages that answer it. */
export interface FixtureQuery {
  readonly query: string;
  readonly relevant: readonly string[];
  /** What the query exercises (shown when a regression is investigated). */
  readonly kind: "exact" | "typo" | "partial" | "identifier" | "phrase" | "morphology";
}

/** The passages. */
export const PASSAGES: readonly FixturePassage[] = [
  { label: "c1", doc: "lease.docx", text: "The tenant shall give sixty days written notice prior to the anniversary date to renew the lease." },
  { label: "c2", doc: "lease.docx", text: "Rent is due on the first day of each month and late payments incur a fee of five percent." },
  { label: "c3", doc: "lease.docx", text: "The landlord may terminate this agreement upon thirty days notice if the tenant breaches any clause." },
  { label: "c4", doc: "lease.docx", text: "Security deposit equals two months rent and is refundable within forty five days after move out." },
  { label: "c5", doc: "lease.docx", text: "Pets are not allowed on the premises without prior written consent from the landlord." },
  { label: "c6", doc: "lease.docx", text: "Maintenance requests must be submitted in writing and the landlord will respond within five business days." },
  { label: "c7", doc: "lease.docx", text: "Utilities including water electricity and internet are the responsibility of the tenant." },
  { label: "c8", doc: "lease.docx", text: "Subletting is prohibited unless approved in advance by the landlord in writing." },
  { label: "b1", doc: "budget.xlsx", text: "Q3 marketing spend 48,200 over budget by 3,100" },
  { label: "b2", doc: "budget.xlsx", text: "Cloud hosting AWS invoice INV-20931 paid 12,480" },
  { label: "b3", doc: "budget.xlsx", text: "Travel and conferences 7,950 under budget" },
  { label: "b4", doc: "budget.xlsx", text: "Payroll engineering team 214,000 per quarter" },
  { label: "b5", doc: "budget.xlsx", text: "Office supplies stationery printer toner 1,260" },
  { label: "b6", doc: "budget.xlsx", text: "Contractor design agency invoice INV-20944 pending approval" },
  { label: "b7", doc: "budget.xlsx", text: "Revenue forecast next quarter growth 8 percent" },
  { label: "b8", doc: "budget.xlsx", text: "Software license renewal due in December annual cost 9,600" },
  { label: "d1", doc: "roadmap.pptx", text: "Product roadmap 2027 launch the mobile app in March" },
  { label: "d2", doc: "roadmap.pptx", text: "Customer retention improved after the onboarding redesign" },
  { label: "d3", doc: "roadmap.pptx", text: "Security review found two critical vulnerabilities in the login flow" },
  { label: "d4", doc: "roadmap.pptx", text: "Performance goal reduce page load time below two seconds" },
  { label: "d5", doc: "roadmap.pptx", text: "Hiring plan five engineers and two designers by June" },
  { label: "d6", doc: "roadmap.pptx", text: "Support tickets decreased thirty percent since the new help center" },
  { label: "d7", doc: "roadmap.pptx", text: "Competitive analysis shows pricing pressure from three rivals" },
  { label: "d8", doc: "roadmap.pptx", text: "Please notice the new logo on the title slide" },
];

/** The labelled queries. */
export const QUERIES: readonly FixtureQuery[] = [
  { query: "renewal notice period", relevant: ["c1"], kind: "morphology" },
  { query: "late fee", relevant: ["c2"], kind: "exact" },
  { query: "security deposit refund", relevant: ["c4"], kind: "partial" },
  { query: "pets allowed", relevant: ["c5"], kind: "exact" },
  { query: "INV-20944", relevant: ["b6"], kind: "identifier" },
  { query: "invoice 20931", relevant: ["b2"], kind: "identifier" },
  { query: "sublet", relevant: ["c8"], kind: "partial" },
  { query: "utilties", relevant: ["c7"], kind: "typo" },
  { query: "maintanence request", relevant: ["c6"], kind: "typo" },
  { query: "mobile app march", relevant: ["d1"], kind: "exact" },
  { query: "page load speed", relevant: ["d4"], kind: "exact" },
  { query: "vulnerabilities login", relevant: ["d3"], kind: "exact" },
  { query: "hiring engineers designers", relevant: ["d5"], kind: "exact" },
  { query: "pricing rivals", relevant: ["d7"], kind: "exact" },
  { query: "help center tickets", relevant: ["d6"], kind: "exact" },
  { query: "customer onboarding", relevant: ["d2"], kind: "exact" },
  { query: "terminate agreement", relevant: ["c3"], kind: "exact" },
  { query: "hosting AWS", relevant: ["b2"], kind: "exact" },
  { query: "marketing budget", relevant: ["b1"], kind: "exact" },
  { query: "payroll", relevant: ["b4"], kind: "exact" },
  { query: "stationery toner", relevant: ["b5"], kind: "exact" },
  { query: "forecast growth", relevant: ["b7"], kind: "exact" },
  { query: "licence renewal december", relevant: ["b8"], kind: "typo" },
  { query: "new logo", relevant: ["d8"], kind: "exact" },
  { query: "within five business days", relevant: ["c6"], kind: "phrase" },
  { query: "writen consent landlord", relevant: ["c5"], kind: "typo" },
  { query: "\"written notice\"", relevant: ["c1"], kind: "phrase" },
  { query: "landlord", relevant: ["c3", "c5", "c6", "c8"], kind: "exact" },
];

//! Ten or more years of a company's accounts: picks each year's figures out of everything the
//! company has filed, puts share counts on today's footing after share splits, works out the
//! ratios, and says in plain words what changed from year to year.

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// One figure from one filing.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub tag: String,
    /// "USD", "shares", "USD/shares", "employee"...
    pub unit: String,
    /// None for a figure at a date (cash, debt); the first day for one over a period.
    pub start: Option<NaiveDate>,
    pub end: NaiveDate,
    pub val: f64,
    pub form: String,
    pub filed: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Money,
    /// Money for each share.
    Each,
    Shares,
    Count,
    Percent,
    Times,
    Days,
}

/// A line of the accounts and the filing tags that carry it, best first.
struct Line {
    key: &'static str,
    unit: Unit,
    /// At the year's last day rather than over the year.
    at_end: bool,
    /// Take the largest of the tags (a company can tag its total and a part of it alike).
    largest: bool,
    tags: &'static [&'static str],
}

const fn over(key: &'static str, tags: &'static [&'static str]) -> Line {
    Line { key, unit: Unit::Money, at_end: false, largest: false, tags }
}
const fn at(key: &'static str, tags: &'static [&'static str]) -> Line {
    Line { key, unit: Unit::Money, at_end: true, largest: false, tags }
}

/// US and international (IFRS) tag names.
const LINES: &[Line] = &[
    Line { key: "revenue", unit: Unit::Money, at_end: false, largest: true, tags: &["Revenues", "RevenueFromContractWithCustomerExcludingAssessedTax", "RevenueFromContractWithCustomerIncludingAssessedTax", "SalesRevenueNet", "SalesRevenueGoodsNet", "SalesRevenueServicesNet", "RevenuesNetOfInterestExpense", "Revenue"] },
    over("cost_of_sales", &["CostOfRevenue", "CostOfGoodsAndServicesSold", "CostOfGoodsSold", "CostOfServices", "CostOfSales"]),
    over("gross_profit", &["GrossProfit"]),
    over("research", &["ResearchAndDevelopmentExpense", "ResearchAndDevelopmentExpenseExcludingAcquiredInProcessCost", "ResearchAndDevelopmentExpenseSoftwareExcludingAcquiredInProcessCost"]),
    over("selling", &["SellingAndMarketingExpense", "MarketingExpense", "SellingExpense", "DistributionCosts", "SalesAndMarketingExpense"]),
    over("admin", &["GeneralAndAdministrativeExpense", "AdministrativeExpense"]),
    over("overheads", &["SellingGeneralAndAdministrativeExpense"]),
    over("restructuring", &["RestructuringCharges", "RestructuringCostsAndAssetImpairmentCharges", "RestructuringSettlementAndImpairmentProvisions"]),
    over("write_downs", &["GoodwillAndIntangibleAssetImpairment", "GoodwillImpairmentLoss", "ImpairmentLossRecognisedInProfitOrLossGoodwill"]),
    over("operating_profit", &["OperatingIncomeLoss", "ProfitLossFromOperatingActivities"]),
    over("interest_cost", &["InterestExpense", "InterestExpenseNonoperating", "InterestExpenseDebt", "InterestExpenseBorrowings", "FinanceCosts"]),
    over("pretax_profit", &["IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest", "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments", "IncomeLossFromContinuingOperationsBeforeIncomeTaxesDomestic", "ProfitLossBeforeTax"]),
    over("tax", &["IncomeTaxExpenseBenefit", "IncomeTaxExpenseContinuingOperations"]),
    over("net_profit", &["NetIncomeLoss", "NetIncomeLossAvailableToCommonStockholdersBasic", "ProfitLossAttributableToOwnersOfParent", "ProfitLoss"]),
    over("net_interest_income", &["InterestIncomeExpenseNet"]),
    over("loan_losses", &["ProvisionForLoanLeaseAndOtherLosses", "ProvisionForCreditLosses", "ProvisionForLoanAndLeaseLosses", "FinancingReceivableCreditLossExpenseReversal"]),
    over("operating_cash", &["NetCashProvidedByUsedInOperatingActivities", "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations", "CashFlowsFromUsedInOperatingActivities"]),
    over("capital_spending", &["PaymentsToAcquirePropertyPlantAndEquipment", "PaymentsToAcquireProductiveAssets", "PaymentsToAcquireOtherPropertyPlantAndEquipment", "PurchaseOfPropertyPlantAndEquipmentClassifiedAsInvestingActivities"]),
    over("depreciation", &["DepreciationDepletionAndAmortization", "DepreciationAmortizationAndAccretionNet", "DepreciationAndAmortization", "DepreciationAmortizationAndOther", "DepreciationExpense", "AdjustmentsForDepreciationAndAmortisationExpense", "DepreciationAndAmortisationExpense", "Depreciation"]),
    over("share_pay", &["ShareBasedCompensation", "AllocatedShareBasedCompensationExpense", "AdjustmentsForSharebasedPayments", "ExpenseFromSharebasedPaymentTransactionsWithEmployees"]),
    over("acquisitions", &["PaymentsToAcquireBusinessesNetOfCashAcquired", "PaymentsToAcquireBusinessesAndInterestInAffiliates", "PaymentsToAcquireBusinessesGross", "CashFlowsUsedInObtainingControlOfSubsidiariesOrOtherBusinessesClassifiedAsInvestingActivities"]),
    over("dividends_paid", &["PaymentsOfDividendsCommonStock", "PaymentsOfDividends", "PaymentsOfOrdinaryDividends", "DividendsPaidClassifiedAsFinancingActivities", "DividendsPaidEquityHoldersOfParentClassifiedAsFinancingActivities", "DividendsPaid"]),
    over("buybacks", &["PaymentsForRepurchaseOfCommonStock", "PaymentsForRepurchaseOfEquity", "PaymentsToAcquireOrRedeemEntitysShares", "PurchaseOfTreasuryShares"]),
    over("shares_sold", &["ProceedsFromIssuanceOfCommonStock", "ProceedsFromIssuanceInitialPublicOffering", "ProceedsFromIssuingShares"]),
    at("cash", &["CashAndCashEquivalentsAtCarryingValue", "CashAndDueFromBanks", "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents", "CashAndCashEquivalents"]),
    at("short_investments", &["ShortTermInvestments", "MarketableSecuritiesCurrent", "AvailableForSaleSecuritiesDebtSecuritiesCurrent", "AvailableForSaleSecuritiesCurrent", "DebtSecuritiesAvailableForSaleExcludingAccruedInterestCurrent"]),
    at("receivables", &["AccountsReceivableNetCurrent", "ReceivablesNetCurrent", "AccountsNotesAndLoansReceivableNetCurrent", "CurrentTradeReceivables", "TradeAndOtherCurrentReceivables"]),
    at("stock_on_hand", &["InventoryNet", "Inventories"]),
    at("current_assets", &["AssetsCurrent", "CurrentAssets"]),
    at("property", &["PropertyPlantAndEquipmentNet", "PropertyPlantAndEquipmentAndFinanceLeaseRightOfUseAssetAfterAccumulatedDepreciationAndAmortization", "PropertyPlantAndEquipment"]),
    at("goodwill", &["Goodwill"]),
    at("other_intangibles", &["FiniteLivedIntangibleAssetsNet", "IntangibleAssetsNetExcludingGoodwill", "IntangibleAssetsOtherThanGoodwill"]),
    at("total_assets", &["Assets"]),
    at("current_liabilities", &["LiabilitiesCurrent", "CurrentLiabilities"]),
    at("deferred_revenue", &["ContractWithCustomerLiabilityCurrent", "DeferredRevenueCurrent", "ContractWithCustomerLiability", "DeferredRevenue", "CurrentContractLiabilities"]),
    at("lease_debt", &["OperatingLeaseLiability", "LeaseLiabilities"]),
    at("equity", &["StockholdersEquity", "EquityAttributableToOwnersOfParent", "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest", "Equity"]),
    at("loans", &["FinancingReceivableExcludingAccruedInterestBeforeAllowanceForCreditLoss", "LoansAndLeasesReceivableNetReportedAmount", "LoansAndLeasesReceivableGrossCarryingAmount"]),
    at("deposits", &["Deposits"]),
    at("signed_orders", &["RevenueRemainingPerformanceObligation"]),
    Line { key: "eps", unit: Unit::Each, at_end: false, largest: false, tags: &["EarningsPerShareDiluted", "EarningsPerShareBasicAndDiluted", "DilutedEarningsLossPerShare", "EarningsPerShareBasic"] },
    Line { key: "dividend", unit: Unit::Each, at_end: false, largest: false, tags: &["CommonStockDividendsPerShareDeclared", "CommonStockDividendsPerShareCashPaid", "DividendsPaidOrdinarySharesPerShare"] },
    Line { key: "shares", unit: Unit::Shares, at_end: false, largest: false, tags: &["WeightedAverageNumberOfDilutedSharesOutstanding", "WeightedAverageNumberOfShareOutstandingBasicAndDiluted", "AdjustedWeightedAverageShares", "WeightedAverageNumberOfSharesOutstandingBasic", "WeightedAverageShares"] },
    Line { key: "staff", unit: Unit::Count, at_end: true, largest: false, tags: &["EntityNumberOfEmployees", "NumberOfEmployees"] },
];

/// Debt comes in parts: due after a year, due within one, and short-term borrowing.
const DEBT_LONG: &[&str] = &["LongTermDebtNoncurrent", "LongTermDebtAndCapitalLeaseObligations", "ConvertibleDebtNoncurrent", "ConvertibleNotesPayableNoncurrent", "ConvertibleLongTermNotesPayable", "SeniorNotesNoncurrent", "LongTermNotesPayable", "LongtermBorrowings", "NoncurrentPortionOfNoncurrentBondsIssued", "BondsIssued"];
const DEBT_WITHIN: &[&str] = &["LongTermDebtCurrent", "LongTermDebtAndCapitalLeaseObligationsCurrent", "ConvertibleDebtCurrent", "ConvertibleNotesPayableCurrent", "CurrentPortionOfLongtermBorrowings"];
const DEBT_SHORT: &[&str] = &["ShortTermBorrowings", "CommercialPaper", "ShorttermBorrowings"];
const DEBT_CURRENT_ALL: &[&str] = &["DebtCurrent"];
const DEBT_ALL: &[&str] = &["LongTermDebt", "Borrowings"];

/// What a line is measured in; money when it is not one of the usual lines.
pub fn unit_of(key: &str) -> Unit {
    ROWS.iter().find(|r| r.1 == key).map(|r| r.3).or_else(|| LINES.iter().find(|l| l.key == key).map(|l| l.unit)).unwrap_or(Unit::Money)
}

/// Every filing tag this module reads.
pub fn wanted(tag: &str) -> bool {
    LINES.iter().any(|l| l.tags.contains(&tag)) || [DEBT_LONG, DEBT_WITHIN, DEBT_SHORT, DEBT_CURRENT_ALL, DEBT_ALL].iter().any(|t| t.contains(&tag))
}

/// A year of the accounts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Year {
    /// "FY2025".
    pub label: String,
    /// The year's last day (YYYY-MM-DD).
    pub end: String,
    /// Where the figures came from: "SEC", "Yahoo", or a report's name.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub url: Option<String>,
}

/// Sales (or another measure) divided into parts: by division, product or region.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Split {
    /// "Sales by division", "Sales by region"...
    pub title: String,
    /// "money" or "percent" and so on; money when missing.
    #[serde(default)]
    pub unit: Option<Unit>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    /// One for each year of the accounts.
    pub values: Vec<Option<f64>>,
}

/// A measure of the company's own: passengers, milk collected, tests processed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extra {
    pub label: String,
    pub unit: Unit,
    #[serde(default)]
    pub about: Option<String>,
    pub values: Vec<Option<f64>>,
}

/// Something a report says about a year.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub year: String,
    /// "headline", "change", "outlook", "risk", "people", "project"...
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
}

/// A company's yearly accounts, oldest year first. `lines` holds one value a year for each line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Accounts {
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub name: String,
    pub currency: String,
    pub years: Vec<Year>,
    pub lines: BTreeMap<String, Vec<Option<f64>>>,
    #[serde(default)]
    pub extras: Vec<Extra>,
    #[serde(default)]
    pub splits: Vec<Split>,
    #[serde(default)]
    pub notes: Vec<Note>,
    /// Share splits found and allowed for ("4 for 1, 2021").
    #[serde(default)]
    pub share_splits: Vec<String>,
    /// Where the company's new annual reports can be found, for one the stock exchange's list
    /// does not cover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports: Option<ReportPlace>,
}

/// Where to look for a company's new annual report. In each of these `{year}` stands for the
/// financial year and `{next}` for the year after it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReportPlace {
    /// A page that lists reports, or the report's own page.
    pub page: String,
    /// What the report's link has to contain, every one of them; `|` between alternatives.
    /// Empty when `page` is the report's own page.
    #[serde(default)]
    pub link: Vec<String>,
}

impl Accounts {
    pub fn get(&self, key: &str, year: usize) -> Option<f64> {
        self.lines.get(key).and_then(|v| v.get(year).copied().flatten())
    }

    pub(crate) fn set(&mut self, key: &str, year: usize, v: Option<f64>) {
        let n = self.years.len();
        self.lines.entry(key.to_string()).or_insert_with(|| vec![None; n])[year] = v;
    }

    /// Drops all but the last `keep` years.
    pub fn trim(&mut self, keep: usize) {
        let cut = self.years.len().saturating_sub(keep);
        if cut == 0 {
            return;
        }
        self.years.drain(..cut);
        let lists = self.lines.values_mut().chain(self.extras.iter_mut().map(|e| &mut e.values)).chain(self.splits.iter_mut().flat_map(|s| s.parts.iter_mut().map(|p| &mut p.values)));
        for v in lists {
            v.drain(..cut.min(v.len()));
        }
    }

    /// Is every list as long as the years? A hand-made file might not be.
    pub fn sound(&self) -> bool {
        let n = self.years.len();
        n > 0
            && self.years.windows(2).all(|w| w[0].end < w[1].end)
            && self.years.iter().all(|y| NaiveDate::parse_from_str(&y.end, "%Y-%m-%d").is_ok())
            && self.lines.values().all(|v| v.len() == n)
            && self.extras.iter().all(|e| e.values.len() == n)
            && self.splits.iter().all(|s| s.parts.iter().all(|p| p.values.len() == n))
    }

    /// Where a year is, making room for it (all blank) when it is new.
    pub(crate) fn slot(&mut self, y: &Year) -> usize {
        if let Some(i) = self.years.iter().position(|m| m.label == y.label) {
            return i;
        }
        let i = self.years.iter().position(|m| m.end > y.end).unwrap_or(self.years.len());
        self.years.insert(i, y.clone());
        let lists = self.lines.values_mut().chain(self.extras.iter_mut().map(|e| &mut e.values)).chain(self.splits.iter_mut().flat_map(|s| s.parts.iter_mut().map(|p| &mut p.values)));
        for v in lists {
            v.insert(i, None);
        }
        i
    }

    /// These accounts without their first `n` years.
    pub fn after_first(mut self, n: usize) -> Accounts {
        let left = self.years.len().saturating_sub(n);
        self.trim(left);
        self
    }

    /// These accounts as they stood before a year's last day.
    pub fn before(&self, end: &str) -> Accounts {
        let mut a = self.clone();
        let n = a.years.iter().filter(|y| y.end.as_str() < end).count();
        a.years.truncate(n);
        a.lines.values_mut().for_each(|v| v.truncate(n));
        a.extras.iter_mut().for_each(|e| e.values.truncate(n));
        a.splits.iter_mut().for_each(|s| s.parts.iter_mut().for_each(|p| p.values.truncate(n)));
        a.notes.retain(|x| a.years.iter().any(|y| y.label == x.year));
        a
    }

    /// Keeps what an older copy of these accounts has and this has not. If the share has been
    /// split since, the older per-share figures are put on the new footing first.
    pub fn keep_from(&mut self, old: &Accounts) {
        let mut old = old.clone();
        let both = self.years.iter().enumerate().rev().find_map(|(i, y)| {
            let j = old.years.iter().position(|m| m.label == y.label)?;
            Some(self.get("shares", i)? / old.get("shares", j)?)
        });
        if let Some(m) = both.and_then(split_ratio) {
            for (key, by) in [("shares", m), ("eps", 1.0 / m), ("dividend", 1.0 / m)] {
                old.lines.get_mut(key).into_iter().flatten().flatten().for_each(|v| *v *= by);
            }
        }
        self.fill_from(&old);
    }

    /// Adds years this has not got (and lines a year is missing) from another source. Figures
    /// already here win. Only done when both are in the same currency.
    pub fn fill_from(&mut self, other: &Accounts) {
        if self.years.is_empty() {
            let (symbol, name) = (std::mem::take(&mut self.symbol), std::mem::take(&mut self.name));
            *self = other.clone();
            self.symbol = symbol;
            if !name.is_empty() {
                self.name = name;
            }
            return;
        }
        if other.currency != self.currency {
            return;
        }
        for (j, y) in other.years.iter().enumerate() {
            let i = self.slot(y);
            for (k, v) in &other.lines {
                if self.get(k, i).is_none() {
                    if let Some(x) = v.get(j).copied().flatten() {
                        self.set(k, i, Some(x));
                    }
                }
            }
        }
    }
}

/// The financial year a period belongs to. A year that ends in the first week of January is
/// the one before (52- and 53-week years).
pub fn year_label(end: NaiveDate) -> String {
    let y = if end.month() == 1 && end.day() <= 7 { end.year() - 1 } else { end.year() };
    format!("FY{y}")
}

fn is_annual(form: &str) -> bool {
    matches!(form.trim_end_matches("/A"), "10-K" | "20-F" | "40-F" | "10-KT")
}

fn is_year(f: &Fact) -> bool {
    f.start.is_some_and(|s| (350..=380).contains(&(f.end - s).num_days()))
}

fn is_currency(u: &str) -> bool {
    u.len() == 3 && u.chars().all(|c| c.is_ascii_uppercase())
}

/// Share splits, found where a later filing restates the same period's share count by a whole
/// multiple: the filing date it first shows, and the multiple (0.1 for a 1-for-10). A company
/// that gives its share count only by class is read from its earnings per share instead.
pub fn find_splits(facts: &[Fact]) -> Vec<(NaiveDate, f64)> {
    let tags = |key: &str| LINES.iter().find(|l| l.key == key).map(|l| l.tags).unwrap_or(&[]);
    let restated = |key: &str, unit: fn(&str) -> bool| -> Vec<(NaiveDate, f64)> {
        restatements(facts.iter().filter(|f| f.start.is_some() && unit(&f.unit) && f.val != 0.0 && tags(key).contains(&f.tag.as_str())).collect(), key == "eps")
    };
    let mut out = restated("shares", |u| u == "shares");
    // Earnings are also restated for new accounting rules, so they only count for the time
    // before there are share counts to go by.
    let counted_from = facts.iter().filter(|f| f.start.is_some() && f.unit == "shares" && tags("shares").contains(&f.tag.as_str())).map(|f| f.filed).min();
    out.extend(restated("eps", |u| u.ends_with("/shares")).into_iter().filter(|(d, m)| counted_from.is_none_or(|c| *d <= c) && !(0.5..2.0).contains(m)));
    out.sort_by_key(|x| x.0);
    out
}

fn restatements(mut fs: Vec<&Fact>, per_share: bool) -> Vec<(NaiveDate, f64)> {
    fs.sort_by_key(|f| f.filed);
    let mut latest: HashMap<(&str, Option<NaiveDate>, NaiveDate), f64> = HashMap::new();
    let mut out = Vec::new();
    let mut i = 0;
    while i < fs.len() {
        let day = fs[i].filed;
        let batch: Vec<&Fact> = fs[i..].iter().take_while(|f| f.filed == day).copied().collect();
        i += batch.len();
        let mut ratios: Vec<f64> = batch.iter().filter_map(|f| latest.get(&(f.tag.as_str(), f.start, f.end)).map(|old| if per_share { old / f.val } else { f.val / old })).filter(|r| *r > 0.0).collect();
        ratios.sort_by(f64::total_cmp);
        if let Some(m) = ratios.get(ratios.len() / 2).copied().and_then(split_ratio) {
            out.push((day, m));
            latest.values_mut().for_each(|v| if per_share { *v /= m } else { *v *= m });
        }
        for f in batch {
            latest.insert((f.tag.as_str(), f.start, f.end), f.val);
        }
    }
    out
}

/// The split a ratio stands for, if it is close to one companies use.
fn split_ratio(r: f64) -> Option<f64> {
    const USED: &[f64] = &[1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 12.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 100.0];
    let (big, down) = if r >= 1.0 { (r, false) } else { (1.0 / r, true) };
    USED.iter().find(|u| (big / **u - 1.0).abs() < 0.03).map(|u| if down { 1.0 / u } else { *u })
}

/// Builds the yearly accounts from everything a company has filed. The latest filing's figure
/// for a year wins, so restated years show as restated.
pub fn build(facts: &[Fact], keep: usize) -> Accounts {
    // The accounts' currency: the one most yearly totals are in.
    let core: HashSet<&str> = LINES.iter().filter(|l| matches!(l.key, "revenue" | "net_profit" | "operating_cash")).flat_map(|l| l.tags.iter().copied()).collect();
    let mut by_ccy: BTreeMap<&str, usize> = BTreeMap::new();
    for f in facts.iter().filter(|f| core.contains(f.tag.as_str()) && is_currency(&f.unit) && is_annual(&f.form) && is_year(f)) {
        *by_ccy.entry(&f.unit).or_default() += 1;
    }
    let Some(currency) = by_ccy.iter().max_by_key(|(_, n)| **n).map(|(c, _)| c.to_string()) else { return Accounts::default() };
    // The year ends: one for each label, the one with the most figures.
    let mut ends: BTreeMap<NaiveDate, usize> = BTreeMap::new();
    for f in facts.iter().filter(|f| core.contains(f.tag.as_str()) && f.unit == currency && is_annual(&f.form) && is_year(f)) {
        *ends.entry(f.end).or_default() += 1;
    }
    let mut by_label: BTreeMap<String, (usize, NaiveDate)> = BTreeMap::new();
    for (e, n) in ends {
        let slot = by_label.entry(year_label(e)).or_insert((n, e));
        if n > slot.0 {
            *slot = (n, e);
        }
    }
    let mut years: Vec<NaiveDate> = by_label.into_values().map(|(_, e)| e).collect();
    years.sort();
    // Years before it sold anything (a shell it was listed through) say nothing.
    let sales = LINES.iter().find(|l| l.key == "revenue").map(|l| l.tags).unwrap_or(&[]);
    if let Some(from) = years.iter().position(|e| facts.iter().any(|f| f.end == *e && f.val > 0.0 && f.unit == currency && is_year(f) && is_annual(&f.form) && sales.contains(&f.tag.as_str()))) {
        years.drain(..from);
    }
    let years = years.split_off(years.len().saturating_sub(keep));

    // The latest filed figure for each tag, unit and year end.
    let each = format!("{currency}/shares");
    let mut last: HashMap<(&str, &str, bool, NaiveDate), &Fact> = HashMap::new();
    for f in facts.iter().filter(|f| is_annual(&f.form) && (f.start.is_none() || is_year(f))) {
        let k = (f.tag.as_str(), f.unit.as_str(), f.start.is_none(), f.end);
        let slot = last.entry(k).or_insert(f);
        if f.filed > slot.filed {
            *slot = f;
        }
    }
    let splits = find_splits(facts);
    let to_today = |filed: NaiveDate| splits.iter().filter(|(d, _)| *d > filed).map(|(_, m)| m).product::<f64>();
    let find = |tag: &str, unit: &str, at_end: bool, end: NaiveDate| last.get(&(tag, unit, at_end, end)).copied();
    let first = |tags: &[&str], end: NaiveDate| tags.iter().find_map(|t| find(t, &currency, true, end)).map(|f| f.val);

    let mut a = Accounts {
        currency: currency.clone(),
        years: years.iter().map(|e| Year { label: year_label(*e), end: e.to_string(), source: "SEC".into(), url: None }).collect(),
        share_splits: splits.iter().filter(|(d, _)| years.first().is_some_and(|y| d > y)).map(|(d, m)| if *m >= 1.0 { format!("{m} for 1, by {}", d.year()) } else { format!("1 for {}, by {}", (1.0 / m).round(), d.year()) }).collect(),
        ..Default::default()
    };
    for l in LINES {
        for (i, end) in years.iter().enumerate() {
            let v = match l.unit {
                Unit::Money => {
                    let mut found = l.tags.iter().filter_map(|t| find(t, &currency, l.at_end, *end)).map(|f| f.val);
                    if l.largest { found.reduce(f64::max) } else { found.next() }
                }
                Unit::Each => l.tags.iter().find_map(|t| find(t, &each, false, *end)).map(|f| f.val / to_today(f.filed)),
                Unit::Shares => l.tags.iter().find_map(|t| find(t, "shares", false, *end)).map(|f| f.val * to_today(f.filed)),
                // Staff are counted in units named however the company likes.
                _ => l.tags.iter().find_map(|t| facts.iter().filter(|f| f.tag == *t && f.end == *end && is_annual(&f.form) && f.val > 0.0).max_by(|a, b| a.filed.cmp(&b.filed).then(a.val.total_cmp(&b.val)))).map(|f| f.val),
            };
            if v.is_some() {
                a.set(l.key, i, v);
            }
        }
    }
    for (i, end) in years.iter().enumerate() {
        let long = first(DEBT_LONG, *end);
        let within = first(DEBT_CURRENT_ALL, *end).or_else(|| match (first(DEBT_WITHIN, *end), first(DEBT_SHORT, *end)) {
            (None, None) => None,
            (x, y) => Some(x.unwrap_or(0.0) + y.unwrap_or(0.0)),
        });
        let debt = match (long, within, first(DEBT_ALL, *end)) {
            (Some(l), w, _) => Some(l + w.unwrap_or(0.0)),
            (None, w, Some(all)) => Some(all.max(w.unwrap_or(0.0))),
            (None, w, None) => w,
        };
        if debt.is_some() {
            a.set("debt", i, debt);
        }
    }
    a
}

/// Fills in what can be worked out from the other lines. Safe to run more than once.
pub fn complete(a: &mut Accounts) {
    for i in 0..a.years.len() {
        let g = |k: &str| a.get(k, i);
        let mut put: Vec<(&str, Option<f64>)> = Vec::new();
        let minus = |x: Option<f64>, y: Option<f64>| Some(x? - y?);
        if g("gross_profit").is_none() {
            put.push(("gross_profit", minus(g("revenue"), g("cost_of_sales")).filter(|v| *v >= 0.0)));
        }
        if g("overheads").is_none() {
            put.push(("overheads", match (g("selling"), g("admin")) { (Some(s), Some(m)) => Some(s + m), _ => None }));
        }
        if g("free_cash").is_none() {
            put.push(("free_cash", minus(g("operating_cash"), g("capital_spending").map(f64::abs))));
        }
        let cash = g("cash").map(|c| c + g("short_investments").unwrap_or(0.0));
        if g("net_cash").is_none() {
            // Investments that were large last year and are not reported this year are more likely
            // under another name than gone.
            let lost = g("short_investments").is_none() && i > 0 && a.get("short_investments", i - 1).is_some_and(|s| s > 0.25 * a.get("cash", i - 1).unwrap_or(0.0));
            put.push(("net_cash", cash.filter(|_| !lost).map(|c| c - g("debt").unwrap_or(0.0))));
        }
        if g("dividend").is_none() {
            put.push(("dividend", match (g("dividends_paid"), g("shares")) { (Some(d), Some(s)) if s > 0.0 && d != 0.0 => Some(d.abs() / s), _ => None }));
        }
        if g("eps").is_none() {
            put.push(("eps", match (g("net_profit"), g("shares")) { (Some(n), Some(s)) if s > 0.0 => Some(n / s), _ => None }));
        }
        if g("shares").is_none() {
            // Given by class only: profit over earnings per share, when that is not too rounded.
            put.push(("shares", match (g("net_profit"), g("eps")) { (Some(n), Some(e)) if e.abs() >= 0.1 && n * e > 0.0 => Some(n / e), _ => None }));
        }
        for (k, v) in put {
            if v.is_some() {
                a.set(k, i, v);
            }
        }
        // A quarter's dividend is sometimes tagged as the year's; what was paid out settles it.
        // A company's own report is taken at its word: after a stop, a dividend can be declared in
        // one year and mostly paid in the next.
        if a.years[i].source != "SEC" {
            continue;
        }
        if let (Some(d), Some(p), Some(s)) = (a.get("dividend", i), a.get("dividends_paid", i), a.get("shares", i)) {
            let worked = p.abs() / s;
            if s > 0.0 && worked > 0.0 && !(0.7..=1.4).contains(&(d / worked)) {
                a.set("dividend", i, Some(worked));
            }
        }
    }
}

/// A line for the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub key: String,
    pub label: String,
    pub group: &'static str,
    pub unit: Unit,
    pub about: Option<String>,
    pub values: Vec<Option<f64>>,
}

type Calc = fn(&Accounts, usize) -> Option<f64>;

fn over_revenue(a: &Accounts, k: &str, i: usize) -> Option<f64> {
    Some(a.get(k, i)? / a.get("revenue", i).filter(|r| *r > 0.0)?)
}

fn grew(a: &Accounts, k: &str, i: usize) -> Option<f64> {
    let (p, c) = (a.get(k, i.checked_sub(1)?)?, a.get(k, i)?);
    (p > 0.0 && next_year(a, i)).then_some(c / p - 1.0)
}

/// Does year `i` follow straight on from the one before it? (There can be gaps.)
fn next_year(a: &Accounts, i: usize) -> bool {
    let d = |j: usize| NaiveDate::parse_from_str(&a.years[j].end, "%Y-%m-%d").ok();
    match (i.checked_sub(1).and_then(d), d(i)) {
        (Some(p), Some(c)) => (c - p).num_days() < 400,
        _ => false,
    }
}

fn tax_rate(a: &Accounts, i: usize) -> Option<f64> {
    let p = a.get("pretax_profit", i).filter(|p| *p > 0.0)?;
    Some(a.get("tax", i)? / p)
}

fn return_on_capital(a: &Accounts, i: usize) -> Option<f64> {
    let op = a.get("operating_profit", i)?;
    let capital = a.get("equity", i)? + a.get("debt", i).unwrap_or(0.0);
    let after_tax = op * (1.0 - tax_rate(a, i).unwrap_or(0.21).clamp(0.0, 0.35));
    (capital > 0.0).then_some(after_tax / capital)
}

fn days(a: &Accounts, k: &str, of: &str, i: usize) -> Option<f64> {
    Some(a.get(k, i)? / a.get(of, i).filter(|r| *r > 0.0)? * 365.0)
}

enum Src {
    Line,
    Calc(Calc),
}
use Src::{Calc as C, Line as L};

/// Every row of the page: group, key, label, unit, where it comes from, what it means.
const ROWS: &[(&str, &str, &str, Unit, Src, &str)] = &[
    ("Sales and profit", "revenue", "Revenue", Unit::Money, L, ""),
    ("Sales and profit", "revenue_growth", "Revenue growth", Unit::Percent, C(|a, i| grew(a, "revenue", i)), "On the year before"),
    ("Sales and profit", "gross_profit", "Gross profit", Unit::Money, L, "Revenue less what it cost to make or buy what was sold"),
    ("Sales and profit", "operating_profit", "Operating profit", Unit::Money, L, "Before interest and tax"),
    ("Sales and profit", "pretax_profit", "Profit before tax", Unit::Money, L, ""),
    ("Sales and profit", "tax_rate", "Tax rate paid", Unit::Percent, C(tax_rate), "Tax charge against profit before tax"),
    ("Sales and profit", "net_profit", "Net profit", Unit::Money, L, ""),
    ("Sales and profit", "profit_growth", "Net profit growth", Unit::Percent, C(|a, i| grew(a, "net_profit", i)), "On the year before; blank after a loss"),
    ("Sales and profit", "net_interest_income", "Net interest income", Unit::Money, L, "What a bank earns on loans less what it pays on deposits"),
    ("Sales and profit", "loan_losses", "Set aside for bad loans", Unit::Money, L, ""),
    ("Margins", "gross_margin", "Gross margin", Unit::Percent, C(|a, i| over_revenue(a, "gross_profit", i)), "Gross profit out of each dollar of revenue"),
    ("Margins", "operating_margin", "Operating margin", Unit::Percent, C(|a, i| over_revenue(a, "operating_profit", i)), ""),
    ("Margins", "net_margin", "Net margin", Unit::Percent, C(|a, i| over_revenue(a, "net_profit", i)), ""),
    ("Margins", "free_cash_margin", "Free cash margin", Unit::Percent, C(|a, i| over_revenue(a, "free_cash", i)), "Free cash flow out of each dollar of revenue"),
    ("Where the money goes", "cost_of_sales", "Cost of sales", Unit::Money, L, ""),
    ("Where the money goes", "research", "Research and development", Unit::Money, L, ""),
    ("Where the money goes", "research_share", "Research, share of revenue", Unit::Percent, C(|a, i| over_revenue(a, "research", i)), ""),
    ("Where the money goes", "overheads", "Selling and admin", Unit::Money, L, ""),
    ("Where the money goes", "overheads_share", "Selling and admin, share of revenue", Unit::Percent, C(|a, i| over_revenue(a, "overheads", i)), ""),
    ("Where the money goes", "share_pay", "Staff paid in shares", Unit::Money, L, "Counted as a cost, but not paid in cash; it adds to the share count"),
    ("Where the money goes", "share_pay_share", "Staff paid in shares, share of revenue", Unit::Percent, C(|a, i| over_revenue(a, "share_pay", i)), ""),
    ("Where the money goes", "depreciation", "Wear and tear (depreciation)", Unit::Money, L, ""),
    ("Where the money goes", "restructuring", "Restructuring", Unit::Money, L, "Layoffs, closures and the like"),
    ("Where the money goes", "write_downs", "Write-downs of past takeovers", Unit::Money, L, ""),
    ("Where the money goes", "interest_cost", "Interest paid on debt", Unit::Money, L, ""),
    ("Cash", "operating_cash", "Cash from the business", Unit::Money, L, ""),
    ("Cash", "capital_spending", "Capital spending", Unit::Money, L, "Buildings, plant and equipment"),
    ("Cash", "capital_share", "Capital spending, share of revenue", Unit::Percent, C(|a, i| over_revenue(a, "capital_spending", i)), ""),
    ("Cash", "free_cash", "Free cash flow", Unit::Money, L, "Cash from the business less capital spending"),
    ("Cash", "cash_backing", "Free cash for each dollar of profit", Unit::Times, C(|a, i| Some(a.get("free_cash", i)? / a.get("net_profit", i).filter(|n| *n > 0.0)?)), "Near or above 1 means the profit turned up as cash"),
    ("Cash", "acquisitions", "Spent on takeovers", Unit::Money, L, ""),
    ("Cash", "dividends_paid", "Dividends paid", Unit::Money, L, ""),
    ("Cash", "buybacks", "Own shares bought back", Unit::Money, L, ""),
    ("Cash", "shares_sold", "New shares sold", Unit::Money, L, ""),
    ("What it owns and owes", "cash", "Cash", Unit::Money, L, ""),
    ("What it owns and owes", "short_investments", "Short-term investments", Unit::Money, L, ""),
    ("What it owns and owes", "debt", "Debt", Unit::Money, L, "Leases left out"),
    ("What it owns and owes", "net_cash", "Net cash", Unit::Money, L, "Cash and short-term investments less debt; negative means net debt"),
    ("What it owns and owes", "lease_debt", "Owed on leases", Unit::Money, L, ""),
    ("What it owns and owes", "interest_cover", "Interest cover", Unit::Times, C(|a, i| Some(a.get("operating_profit", i)? / a.get("interest_cost", i).filter(|x| *x > 0.0)?)), "Times operating profit covers the interest bill"),
    ("What it owns and owes", "current_ratio", "Current ratio", Unit::Times, C(|a, i| Some(a.get("current_assets", i)? / a.get("current_liabilities", i).filter(|x| *x > 0.0)?)), "Due in within a year against due out; under 1 can be tight"),
    ("What it owns and owes", "receivables", "Owed by customers", Unit::Money, L, ""),
    ("What it owns and owes", "receivable_days", "Days to be paid", Unit::Days, C(|a, i| days(a, "receivables", "revenue", i)), "Rising fast can mean sales are being pulled forward"),
    ("What it owns and owes", "stock_on_hand", "Stock on hand", Unit::Money, L, ""),
    ("What it owns and owes", "stock_days", "Days of stock", Unit::Days, C(|a, i| days(a, "stock_on_hand", "cost_of_sales", i)), "Rising fast can mean goods are not selling"),
    ("What it owns and owes", "deferred_revenue", "Paid in advance by customers", Unit::Money, L, ""),
    ("What it owns and owes", "signed_orders", "Signed but not yet earned", Unit::Money, L, "Contracted revenue still to come"),
    ("What it owns and owes", "property", "Property and equipment", Unit::Money, L, ""),
    ("What it owns and owes", "goodwill", "Goodwill", Unit::Money, L, "Paid for takeovers above what the assets were worth"),
    ("What it owns and owes", "loans", "Loans to customers", Unit::Money, L, ""),
    ("What it owns and owes", "deposits", "Deposits", Unit::Money, L, ""),
    ("What it owns and owes", "total_assets", "Total assets", Unit::Money, L, ""),
    ("What it owns and owes", "equity", "Equity", Unit::Money, L, ""),
    ("For each share", "eps", "Earnings per share", Unit::Each, L, "On today's share count after splits"),
    ("For each share", "dividend", "Dividend per share", Unit::Each, L, ""),
    ("For each share", "payout", "Share of profit paid as dividends", Unit::Percent, C(|a, i| Some(a.get("dividends_paid", i)?.abs() / a.get("net_profit", i).filter(|n| *n > 0.0)?)), ""),
    ("For each share", "shares", "Shares", Unit::Shares, L, "Average over the year, on today's footing after splits"),
    ("For each share", "shares_growth", "Change in shares", Unit::Percent, C(|a, i| grew(a, "shares", i)), "Falling means buybacks; rising means each share owns less"),
    ("How well it uses money", "return_on_equity", "Return on equity", Unit::Percent, C(|a, i| Some(a.get("net_profit", i)? / a.get("equity", i).filter(|e| *e > 0.0)?)), "Net profit against equity"),
    ("How well it uses money", "return_on_capital", "Return on capital", Unit::Percent, C(return_on_capital), "Operating profit after tax against equity plus debt"),
    ("People", "staff", "Staff", Unit::Count, L, ""),
    ("People", "revenue_per_staff", "Revenue for each person", Unit::Money, C(|a, i| Some(a.get("revenue", i)? / a.get("staff", i).filter(|s| *s > 0.0)?)), ""),
];

/// The page's rows, leaving out lines the company has never reported.
pub fn rows(a: &Accounts) -> Vec<Row> {
    let n = a.years.len();
    let mut out: Vec<Row> = ROWS
        .iter()
        .map(|(group, key, label, unit, src, about)| Row {
            key: key.to_string(),
            label: label.to_string(),
            group,
            unit: *unit,
            about: (!about.is_empty()).then(|| about.to_string()),
            values: (0..n).map(|i| match src { L => a.get(key, i), C(f) => f(a, i) }.filter(|v| v.is_finite())).collect(),
        })
        .filter(|r| r.values.iter().any(|v| v.is_some_and(|x| x != 0.0)))
        .collect();
    out.extend(a.extras.iter().enumerate().map(|(k, e)| Row { key: format!("extra{k}"), label: e.label.clone(), group: "The company's own measures", unit: e.unit, about: e.about.clone(), values: e.values.clone() }));
    out
}

/// Something that changed in a year, in plain words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub year: String,
    /// "good", "bad" or "note".
    pub tone: &'static str,
    /// How much it matters, for putting the biggest first.
    pub weight: f64,
    pub text: String,
}

fn pct(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

fn pct1(x: f64) -> String {
    format!("{:.1}%", x * 100.0)
}

/// "12.3 billion".
fn amount(x: f64) -> String {
    let a = x.abs();
    match a {
        a if a >= 9.995e11 => format!("{:.2} trillion", a / 1e12),
        a if a >= 9.995e8 => format!("{:.1} billion", a / 1e9),
        a if a >= 1e6 => format!("{:.0} million", a / 1e6),
        a => format!("{a:.0}"),
    }
}

/// What stands out in each year against the one before, the newest year first and the biggest
/// thing in each year first.
pub fn findings(a: &Accounts) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for i in (1..a.years.len()).rev() {
        if !next_year(a, i) {
            continue;
        }
        let mut f: Vec<Finding> = Vec::new();
        let mut add = |tone: &'static str, weight: f64, text: String| f.push(Finding { year: a.years[i].label.clone(), tone, weight, text });
        let now = |k: &str| a.get(k, i);
        let was = |k: &str| a.get(k, i - 1);
        let rev = now("revenue").filter(|r| *r > 0.0);

        if let Some(g) = grew(a, "revenue", i) {
            let before = grew(a, "revenue", i - 1);
            let turn = match before {
                Some(b) if b > 0.02 && g < -0.02 => " after growing the year before",
                Some(b) if b < -0.02 && g > 0.02 => " after falling the year before",
                Some(b) if g > 0.1 && g > b * 1.8 && b > 0.0 => ", much faster than the year before",
                Some(b) if b > 0.1 && g >= 0.0 && g < b * 0.5 => ", a sharp slowdown",
                _ => "",
            };
            if g.abs() < 0.01 && !turn.is_empty() {
                add("bad", 1.5, format!("Revenue stood still{turn}, at {}.", amount(rev.unwrap_or(0.0))));
            } else if g.abs() >= 0.1 || !turn.is_empty() {
                add(if g >= 0.0 { "good" } else { "bad" }, 1.0 + g.abs().min(2.0) * 3.0, format!("Revenue {} {}{turn}, to {}.", if g >= 0.0 { "rose" } else { "fell" }, pct(g.abs()), amount(rev.unwrap_or(0.0))));
            }
        }
        if let (Some(n), Some(p)) = (now("net_profit"), was("net_profit")) {
            if n < 0.0 && p >= 0.0 {
                add("bad", 5.0, format!("Went from a profit to a loss of {}.", amount(n)));
            } else if n >= 0.0 && p < 0.0 {
                add("good", 5.0, format!("Back to a profit of {} after a loss.", amount(n)));
                if a.years[..i].iter().enumerate().all(|(j, _)| a.get("net_profit", j).is_some_and(|x| x < 0.0)) {
                    if let Some(l) = f.last_mut() {
                        l.text = format!("First profit in the years shown: {}.", amount(n));
                    }
                }
            } else if p > 0.0 && (n / p - 1.0).abs() >= 0.25 {
                let c = n / p - 1.0;
                add(if c > 0.0 { "good" } else { "bad" }, 1.5 + c.abs().min(2.0), if c >= 1.0 { format!("Net profit was {:.1} times the year before, at {}.", c + 1.0, amount(n)) } else { format!("Net profit {} {} to {}.", if c > 0.0 { "rose" } else { "fell" }, pct(c.abs()), amount(n)) });
            }
        }
        let mut add = |tone: &'static str, weight: f64, text: String| f.push(Finding { year: a.years[i].label.clone(), tone, weight, text });
        // Margins, when it sold enough for one to mean something.
        for (k, name, step) in [("gross_profit", "Gross margin", 0.02), ("operating_profit", "Operating margin", 0.025)] {
            if let (Some(m), Some(p)) = (over_revenue(a, k, i), over_revenue(a, k, i - 1)) {
                let d = m - p;
                if d.abs() >= step && m.abs() < 1.5 && p.abs() < 1.5 {
                    add(if d > 0.0 { "good" } else { "bad" }, 1.0 + (d.abs() * 15.0).min(3.0), format!("{name} went {} from {} to {}.", if d > 0.0 { "up" } else { "down" }, pct1(p), pct1(m)));
                }
            }
        }
        if let (Some(n), Some(p)) = (now("free_cash"), was("free_cash")) {
            if n < 0.0 && p >= 0.0 {
                add("bad", 3.0, format!("Spent more cash than it brought in: free cash flow of −{}.", amount(n)));
            } else if n >= 0.0 && p < 0.0 {
                add("good", 3.0, format!("Free cash flow turned positive, at {}.", amount(n)));
            }
        }
        if let (Some(n), Some(c)) = (now("net_profit").filter(|n| *n > 0.0), now("free_cash")) {
            if rev.is_some_and(|r| n / r > 0.02) && c > 0.0 && c / n < 0.5 {
                add("note", 1.6, format!("Only {} of the profit turned up as free cash.", pct(c / n)));
            }
        }
        if let (Some(c), Some(p)) = (now("capital_spending"), was("capital_spending").filter(|p| *p > 0.0)) {
            if rev.is_some_and(|r| c / r > 0.05) && c / p >= 1.5 {
                add("note", 2.0 + (c / p - 1.5).min(1.5), format!("Capital spending up {} to {}, {} of revenue.", pct(c / p - 1.0), amount(c), pct(c / rev.unwrap_or(1.0))));
            }
        }
        if let Some(x) = now("acquisitions").filter(|x| *x > 0.0) {
            if let Some(share) = was("total_assets").filter(|t| *t > 0.0).map(|t| x / t).filter(|s| *s >= 0.05) {
                add("note", 2.0 + (share * 8.0).min(3.0), format!("Spent {} on takeovers, {} of everything it owned the year before.", amount(x), pct(share)));
            }
        }
        if let Some(x) = now("write_downs").filter(|x| *x > 0.0) {
            if rev.is_some_and(|r| x / r >= 0.01) {
                add("bad", 2.5 + (x / rev.unwrap_or(1.0) * 5.0).min(2.5), format!("Wrote down past takeovers by {}.", amount(x)));
            }
        }
        if let Some(x) = now("restructuring").filter(|x| *x > 0.0) {
            if rev.is_some_and(|r| x / r >= 0.01) {
                add("note", 1.8 + (x / rev.unwrap_or(1.0) * 10.0).min(1.5), format!("Restructuring cost {}, {} of revenue.", amount(x), pct1(x / rev.unwrap_or(1.0))));
            }
        }
        if let (Some(d), Some(p), Some(t)) = (now("debt"), was("debt"), was("total_assets").filter(|t| *t > 0.0)) {
            let c = (d - p) / t;
            if c >= 0.05 {
                add("note", 1.8 + (c * 8.0).min(2.0), if p > 0.0 { format!("Debt rose from {} to {}.", amount(p), amount(d)) } else { format!("Took on debt of {}.", amount(d)) });
            } else if c <= -0.05 {
                add("good", 1.5 + (-c * 6.0).min(1.5), if d > 0.0 { format!("Paid debt down from {} to {}.", amount(p), amount(d)) } else { format!("Paid off its debt of {}.", amount(p)) });
            }
        }
        if let Some(g) = grew(a, "shares", i) {
            if g >= 0.04 {
                add("bad", 1.2 + (g * 6.0).min(2.0), format!("Share count up {}, so each share owns less.", pct1(g)));
            } else if g <= -0.025 {
                add("good", 1.2 + (-g * 10.0).min(1.5), format!("Share count down {} from buybacks.", pct1(-g)));
            }
        }
        let (dn, dp) = (now("dividend").unwrap_or(0.0), was("dividend").unwrap_or(0.0));
        let paid = |v: Option<f64>| v.is_some_and(|x| x.abs() > 0.0);
        if a.lines.contains_key("dividends_paid") {
            if paid(now("dividends_paid")) && !paid(was("dividends_paid")) && dp <= 0.0 {
                add("good", 2.6, "Started paying a dividend.".into());
            } else if !paid(now("dividends_paid")) && paid(was("dividends_paid")) {
                add("bad", 3.2, "Paid no dividend.".into());
            } else if dp > 0.0 && dn > 0.0 && dn / dp <= 0.9 {
                add("bad", 2.4, format!("Dividend per share cut {}.", pct(1.0 - dn / dp)));
            } else if dp > 0.0 && dn / dp >= 1.2 {
                add("good", 1.4, format!("Dividend per share up {}.", pct(dn / dp - 1.0)));
            }
        }
        if let (Some(g), Some(n), Some(p)) = (grew(a, "revenue", i), days(a, "stock_on_hand", "cost_of_sales", i), days(a, "stock_on_hand", "cost_of_sales", i - 1)) {
            if p >= 20.0 && n - p >= 20.0 && n / p >= 1.25 {
                add("bad", 1.8, format!("Stock on hand went from {p:.0} to {n:.0} days' worth while revenue {}.", if g.abs() < 0.01 { "stood still".into() } else { format!("{} {}", if g > 0.0 { "grew" } else { "fell" }, pct(g.abs())) }));
            }
        }
        if let (Some(n), Some(p)) = (days(a, "receivables", "revenue", i), days(a, "receivables", "revenue", i - 1)) {
            if p >= 15.0 && n - p >= 15.0 && n / p >= 1.25 {
                add("bad", 1.6, format!("Customers took longer to pay: {p:.0} days to {n:.0}."));
            }
        }
        if let (Some(n), Some(p)) = (now("signed_orders"), was("signed_orders").filter(|p| *p > 0.0)) {
            if n / p >= 1.3 {
                add("good", 1.8 + (n / p - 1.3).min(2.0), format!("Signed work still to be earned up {} to {}.", pct(n / p - 1.0), amount(n)));
            } else if n / p <= 0.85 {
                add("bad", 2.0, format!("Signed work still to be earned down {} to {}.", pct(1.0 - n / p), amount(n)));
            }
        }
        for s in a.splits.iter().filter(|s| matches!(s.unit, None | Some(Unit::Money))) {
            for (name, g, share) in part_moves(s, i) {
                add(if g > 0.0 { "good" } else { "bad" }, 1.3 + (share * g.abs().min(2.0) * 4.0).min(2.5), format!("{name} {} {}.", if g > 0.0 { "grew" } else { "shrank" }, pct(g.abs())));
            }
        }
        f.sort_by(|x, y| y.weight.total_cmp(&x.weight));
        out.extend(f);
    }
    out
}

/// Parts of a split that are at least a tenth of it and moved by a fifth or more: name, growth,
/// share of the whole the year before.
fn part_moves(s: &Split, i: usize) -> Vec<(String, f64, f64)> {
    let sum = |j: usize| s.parts.iter().filter_map(|p| p.values.get(j).copied().flatten()).sum::<f64>();
    let was = sum(i - 1);
    if was <= 0.0 {
        return vec![];
    }
    s.parts
        .iter()
        .filter_map(|p| {
            let (b, n) = (p.values.get(i - 1).copied().flatten()?, p.values.get(i).copied().flatten()?);
            let (g, share) = (n / b - 1.0, b / was);
            (b > 0.0 && share >= 0.1 && g.abs() >= 0.2).then(|| (p.name.clone(), g, share))
        })
        .collect()
}

/// The whole stretch in a few figures, for setting companies side by side.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Stretch {
    pub from: String,
    pub to: String,
    pub years: f64,
    /// Yearly compound growth; None when it started from nothing or a loss.
    pub revenue_growth: Option<f64>,
    pub eps_growth: Option<f64>,
    pub operating_margin_then: Option<f64>,
    pub operating_margin_now: Option<f64>,
    pub free_cash_margin_now: Option<f64>,
    pub return_on_capital: Option<f64>,
    /// Change in the share count over the whole stretch.
    pub shares_change: Option<f64>,
    pub net_cash: Option<f64>,
    /// Years with a loss, and years revenue fell.
    pub loss_years: usize,
    pub down_years: usize,
}

/// The last `span` years (or as many as there are).
pub fn stretch(a: &Accounts, span: usize) -> Option<Stretch> {
    let has = |i: &usize| a.get("revenue", *i).is_some_and(|r| r > 0.0);
    let last = (0..a.years.len()).rev().find(has)?;
    let first = (last.saturating_sub(span)..=last).find(has)?;
    let date = |i: usize| NaiveDate::parse_from_str(&a.years[i].end, "%Y-%m-%d").ok();
    let years = ((date(last)? - date(first)?).num_days() as f64 / 365.25).round();
    let growth = |k: &str| crate::fundamentals::cagr(a.get(k, first), a.get(k, last), years);
    Some(Stretch {
        from: a.years[first].label.clone(),
        to: a.years[last].label.clone(),
        years,
        revenue_growth: growth("revenue"),
        eps_growth: growth("eps"),
        operating_margin_then: over_revenue(a, "operating_profit", first),
        operating_margin_now: over_revenue(a, "operating_profit", last),
        free_cash_margin_now: over_revenue(a, "free_cash", last),
        return_on_capital: return_on_capital(a, last),
        shares_change: match (a.get("shares", first).filter(|s| *s > 0.0), a.get("shares", last)) { (Some(f), Some(l)) if last > first => Some(l / f - 1.0), _ => None },
        net_cash: a.get("net_cash", last),
        loss_years: (first + 1..=last).filter(|i| a.get("net_profit", *i).is_some_and(|n| n < 0.0)).count(),
        down_years: (first + 1..=last).filter(|i| grew(a, "revenue", *i).is_some_and(|g| g < 0.0)).count(),
    })
}

/// How a company divides its sales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Division,
    Product,
    Region,
}

/// A year's sales (or operating profit) of one part of a company, from one report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartFact {
    pub axis: Axis,
    /// Operating profit rather than sales.
    pub profit: bool,
    /// As tagged: "zz:WidgetsMember", "country:NZ".
    pub member: String,
    pub end: NaiveDate,
    pub value: f64,
}

/// A tagged part's name in plain words: "zz:CloudServicesMember" becomes "Cloud Services".
pub fn part_name(member: &str) -> String {
    let (space, m) = member.split_once(':').unwrap_or(("", member));
    if space == "country" {
        return country(m).to_string();
    }
    match m {
        "NonUsMember" => return "Outside the US".into(),
        "EMEAMember" => return "Europe, Middle East and Africa".into(),
        "AsiaPacificMember" => return "Asia Pacific".into(),
        "AmericasMember" => return "Americas".into(),
        "ProductMember" => return "Products".into(),
        "ServiceMember" => return "Services".into(),
        "ServiceOtherMember" => return "Other services".into(),
        "AllOtherSegmentsMember" => return "All other".into(),
        _ => {}
    }
    let base = m.strip_suffix("Member").unwrap_or(m);
    let base = ["OperatingSegment", "ReportableSegment", "Segment"].iter().find_map(|s| base.strip_suffix(s)).filter(|b| !b.is_empty()).unwrap_or(base);
    let c: Vec<char> = base.chars().collect();
    let mut out = String::new();
    for (i, ch) in c.iter().enumerate() {
        let edge = i > 0
            && ((ch.is_uppercase() && (c[i - 1].is_lowercase() || c[i - 1].is_ascii_digit() || c.get(i + 1).is_some_and(|n| n.is_lowercase())))
                || (ch.is_ascii_digit() && c[i - 1].is_lowercase()));
        if edge {
            out.push(' ');
        }
        out.push(*ch);
    }
    out.replace(" And ", " and ").replace(" Of ", " of ").replace(" The ", " the ")
}

/// A country's name from its two letters.
pub fn country(code: &str) -> &str {
    match code {
        "US" => "United States",
        "NZ" => "New Zealand",
        "AU" => "Australia",
        "GB" => "United Kingdom",
        "CN" => "China",
        "TW" => "Taiwan",
        "HK" => "Hong Kong",
        "SG" => "Singapore",
        "JP" => "Japan",
        "KR" => "South Korea",
        "DE" => "Germany",
        "FR" => "France",
        "NL" => "Netherlands",
        "IE" => "Ireland",
        "CH" => "Switzerland",
        "CA" => "Canada",
        "MX" => "Mexico",
        "BR" => "Brazil",
        "IN" => "India",
        "IL" => "Israel",
        "IT" => "Italy",
        "ES" => "Spain",
        "NO" => "Norway",
        "DK" => "Denmark",
        "SE" => "Sweden",
        "MY" => "Malaysia",
        "VN" => "Vietnam",
        "TH" => "Thailand",
        "ID" => "Indonesia",
        "PL" => "Poland",
        "TR" => "Turkey",
        "ZA" => "South Africa",
        c => c,
    }
}

/// The parts that add up to the total. Reports tag totals and their pieces alike ("Products"
/// beside each product), so the finest set that comes to the total is the one to show. None
/// when no set does.
fn adding_up(parts: &[(String, f64)], total: f64) -> Option<Vec<usize>> {
    let n = parts.len();
    let sum: f64 = parts.iter().map(|p| p.1).sum();
    let near = |s: f64, tol: f64| (s - total).abs() <= total.abs() * tol;
    if near(sum, 0.005) {
        return Some((0..n).collect());
    }
    // Every set, up to 18 parts (a quarter of a million sets).
    if n > 18 {
        return None;
    }
    let mut best: Option<(u32, u32)> = None;
    for set in 1u32..(1 << n) {
        let s: f64 = (0..n).filter(|i| set >> i & 1 == 1).map(|i| parts[i].1).sum();
        if near(s, 0.0005) && best.is_none_or(|(c, _)| set.count_ones() > c) {
            best = Some((set.count_ones(), set));
        }
    }
    best.filter(|(c, _)| *c > 1).map(|(_, set)| (0..n).filter(|i| set >> i & 1 == 1).collect())
}

/// Sales and operating profit by division, product and region for each year, from the reports'
/// figures (newest report first). A year is taken whole from the newest report that has it, so
/// its parts always belong together. A company that redraws its divisions leaves gaps.
pub fn splits(a: &Accounts, reports: &[Vec<PartFact>]) -> Vec<Split> {
    const NOT_PARTS: &[&str] = &["OperatingSegmentsMember", "ReportableSegmentsMember", "ReportableSubsegmentsMember", "CorporateNonSegmentMember", "IntersegmentEliminationMember", "MaterialReconcilingItemsMember", "SegmentReconcilingItemsMember", "ReportableSegmentAggregationBeforeOtherOperatingSegmentMember"];
    let mut out: Vec<Split> = Vec::new();
    for (axis, profit, title) in [
        (Axis::Division, false, "Sales by division"),
        (Axis::Product, false, "Sales by product"),
        (Axis::Region, false, "Sales by region"),
        (Axis::Division, true, "Operating profit by division"),
    ] {
        let mut names: Vec<String> = Vec::new();
        let mut by_year: Vec<HashMap<String, f64>> = Vec::new();
        for (i, y) in a.years.iter().enumerate() {
            let mut found: HashMap<String, f64> = HashMap::new();
            for r in reports {
                let mut parts: Vec<(String, f64)> = Vec::new();
                for f in r.iter().filter(|f| f.axis == axis && f.profit == profit && f.end.to_string() == y.end && !NOT_PARTS.contains(&f.member.rsplit(':').next().unwrap_or(""))) {
                    let name = part_name(&f.member);
                    // The same part under two sales tags: the larger is the whole of it.
                    match parts.iter_mut().find(|p| p.0 == name) {
                        Some(p) if !profit => p.1 = p.1.max(f.value),
                        Some(_) => {}
                        None => parts.push((name, f.value)),
                    }
                }
                if parts.len() < 2 {
                    continue;
                }
                let keep = if profit { Some((0..parts.len()).collect()) } else { a.get("revenue", i).and_then(|t| adding_up(&parts, t)) };
                if let Some(keep) = keep {
                    found = keep.into_iter().map(|k: usize| parts[k].clone()).collect();
                    break;
                }
            }
            for n in found.keys() {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
            by_year.push(found);
        }
        if names.is_empty() {
            continue;
        }
        let mut parts: Vec<Part> = names.into_iter().map(|n| Part { values: by_year.iter().map(|y| y.get(&n).copied()).collect(), name: n }).collect();
        // Parts still reported first, the biggest first; then dropped ones, latest first.
        let key = |p: &Part| p.values.iter().rposition(|v| v.is_some()).map(|i| (i, p.values[i].unwrap_or(0.0))).unwrap_or((0, 0.0));
        parts.sort_by(|x, y| key(y).0.cmp(&key(x).0).then(key(y).1.total_cmp(&key(x).1)).then(x.name.cmp(&y.name)));
        // The same split told twice (each division is one product) is shown once.
        if out.iter().any(|s| s.title.starts_with("Sales") && !profit && s.parts.iter().map(|p| &p.values).eq(parts.iter().map(|p| &p.values))) {
            continue;
        }
        out.push(Split { title: title.into(), unit: None, parts });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_keeps_years_the_source_dropped() {
        let made = |from: i32, n: i32, shares: f64, eps: f64| Accounts {
            currency: "USD".into(),
            years: (from..from + n).map(|y| Year { label: format!("FY{y}"), end: format!("{y}-12-31"), ..Default::default() }).collect(),
            lines: [("shares".to_string(), vec![Some(shares); n as usize]), ("eps".to_string(), vec![Some(eps); n as usize])].into(),
            ..Default::default()
        };
        // Same footing: the dropped year comes back as it was.
        let mut new = made(2031, 3, 100.0, 4.0);
        new.keep_from(&made(2030, 3, 100.0, 3.0));
        assert_eq!(new.years.len(), 4);
        assert_eq!(new.lines["eps"], [Some(3.0), Some(4.0), Some(4.0), Some(4.0)]);
        // Split two for one in between.
        let mut new = made(2031, 3, 200.0, 2.0);
        new.keep_from(&made(2030, 3, 100.0, 3.0));
        assert_eq!((new.lines["shares"][0], new.lines["eps"][0], new.lines["eps"][1]), (Some(200.0), Some(1.5), Some(2.0)));
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn year(tag: &str, unit: &str, y: i32, val: f64, filed: i32) -> Fact {
        Fact { tag: tag.into(), unit: unit.into(), start: Some(d(&format!("{y}-01-01"))), end: d(&format!("{y}-12-31")), val, form: "10-K".into(), filed: d(&format!("{filed}-02-20")) }
    }

    fn at_end(tag: &str, y: i32, val: f64) -> Fact {
        Fact { start: None, ..year(tag, "USD", y, val, y + 1) }
    }

    #[test]
    fn years_are_named_for_when_they_end() {
        assert_eq!(year_label(d("2031-06-30")), "FY2031");
        assert_eq!(year_label(d("2032-01-02")), "FY2031");
        assert_eq!(year_label(d("2032-01-25")), "FY2032");
    }

    #[test]
    fn the_latest_filing_wins_and_quarters_are_left_out() {
        let mut quarter = year("Revenues", "USD", 2030, 25.0, 2031);
        quarter.start = Some(d("2030-10-01"));
        let mut interim = year("Revenues", "USD", 2030, 999.0, 2033);
        interim.form = "10-Q".into();
        let f = vec![
            year("Revenues", "USD", 2030, 100.0, 2031),
            year("Revenues", "USD", 2030, 95.0, 2032),
            // A part of the total under another tag.
            year("RevenueFromContractWithCustomerExcludingAssessedTax", "USD", 2030, 80.0, 2032),
            quarter,
            interim,
            year("Revenues", "USD", 2031, 120.0, 2032),
            year("CostOfRevenue", "USD", 2031, 70.0, 2032),
            year("NetCashProvidedByUsedInOperatingActivities", "USD", 2031, 30.0, 2032),
            year("PaymentsToAcquirePropertyPlantAndEquipment", "USD", 2031, 12.0, 2032),
            at_end("CashAndCashEquivalentsAtCarryingValue", 2031, 50.0),
            at_end("LongTermDebtNoncurrent", 2031, 40.0),
            at_end("LongTermDebtCurrent", 2031, 5.0),
            at_end("LongTermDebt", 2031, 45.0),
        ];
        let mut a = build(&f, 10);
        complete(&mut a);
        assert_eq!(a.years.iter().map(|y| y.label.as_str()).collect::<Vec<_>>(), ["FY2030", "FY2031"]);
        assert_eq!(a.lines["revenue"], [Some(95.0), Some(120.0)]);
        assert_eq!(a.get("gross_profit", 1), Some(50.0));
        assert_eq!(a.get("free_cash", 1), Some(18.0));
        assert_eq!((a.get("debt", 1), a.get("net_cash", 1)), (Some(45.0), Some(5.0)));
        let r = rows(&a);
        let g = r.iter().find(|r| r.key == "revenue_growth").unwrap();
        assert!((g.values[1].unwrap() - (120.0 / 95.0 - 1.0)).abs() < 1e-9 && g.values[0].is_none());
        assert!(!r.iter().any(|r| r.key == "deposits"));
        assert_eq!(build(&f, 1).years.len(), 1);
        assert!(build(&[], 10).years.is_empty());
    }

    #[test]
    fn share_splits_are_allowed_for() {
        let sh = "WeightedAverageNumberOfDilutedSharesOutstanding";
        let f = vec![
            year("Revenues", "USD", 2028, 90.0, 2029),
            year("Revenues", "USD", 2029, 100.0, 2030),
            year("Revenues", "USD", 2030, 110.0, 2031),
            year(sh, "shares", 2028, 10.0, 2029),
            year(sh, "shares", 2029, 11.0, 2030),
            year("EarningsPerShareDiluted", "USD/shares", 2028, 4.0, 2029),
            // The report after a 4 for 1 split restates the year before, not the one before that.
            year(sh, "shares", 2029, 44.0, 2031),
            year(sh, "shares", 2030, 45.0, 2031),
        ];
        assert_eq!(find_splits(&f), [(d("2031-02-20"), 4.0)]);
        let a = build(&f, 10);
        assert_eq!(a.lines["shares"], [Some(40.0), Some(44.0), Some(45.0)]);
        assert_eq!(a.get("eps", 0), Some(1.0));
        assert_eq!(a.share_splits, ["4 for 1, by 2031"]);
        // Ordinary restatements and slips of a thousand are not splits.
        assert_eq!((split_ratio(1.02), split_ratio(1000.0)), (None, None));
        assert_eq!(split_ratio(0.1), Some(0.1));
        // Earnings per share stand in only while there is no share count.
        let e = "EarningsPerShareDiluted";
        let by_class = vec![year(e, "USD/shares", 2029, 40.0, 2030), year(e, "USD/shares", 2029, 2.0, 2031)];
        assert_eq!(find_splits(&by_class), [(d("2031-02-20"), 20.0)]);
        let both = [by_class, vec![year(sh, "shares", 2029, 9.0, 2030)]].concat();
        assert!(find_splits(&both).is_empty());
    }

    fn made(years: usize, lines: &[(&str, &[Option<f64>])]) -> Accounts {
        Accounts {
            currency: "USD".into(),
            years: (0..years).map(|i| Year { label: format!("FY{}", 2030 + i), end: format!("{}-12-31", 2030 + i), ..Default::default() }).collect(),
            lines: lines.iter().map(|(k, v)| (k.to_string(), v.to_vec())).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn another_source_fills_the_gaps() {
        let mut a = made(2, &[("revenue", &[Some(1.0), None])]);
        let mut b = made(3, &[("revenue", &[Some(9.0), Some(2.0), Some(3.0)]), ("staff", &[None, None, Some(7.0)])]);
        a.fill_from(&b);
        assert_eq!(a.lines["revenue"], [Some(1.0), Some(2.0), Some(3.0)]);
        assert_eq!(a.get("staff", 2), Some(7.0));
        assert!(a.sound());
        b.currency = "NZD".into();
        b.lines.insert("tax".into(), vec![Some(1.0); 3]);
        a.fill_from(&b);
        assert!(!a.lines.contains_key("tax"));
        a.trim(1);
        assert_eq!((a.years[0].label.as_str(), a.lines["revenue"].len()), ("FY2032", 1));
        a.lines.insert("tax".into(), vec![]);
        assert!(!a.sound());
    }

    #[test]
    fn dividends_tagged_by_the_quarter_are_put_right() {
        let mut a = made(1, &[("dividend", &[Some(0.25)]), ("dividends_paid", &[Some(100.0)]), ("shares", &[Some(100.0)])]);
        let mut report = a.clone();
        a.years[0].source = "SEC".into();
        complete(&mut a);
        assert_eq!(a.get("dividend", 0), Some(1.0));
        // A company's own report says what was declared, which can differ from what was paid.
        report.years[0].source = "Annual report".into();
        complete(&mut report);
        assert_eq!(report.get("dividend", 0), Some(0.25));
    }

    #[test]
    fn what_changed() {
        let a = made(3, &[
            ("revenue", &[Some(100.0), Some(150.0), Some(140.0)]),
            ("net_profit", &[Some(-5.0), Some(20.0), Some(-8.0)]),
            ("operating_profit", &[Some(-4.0), Some(30.0), Some(2.0)]),
            ("shares", &[Some(100.0), Some(100.0), Some(110.0)]),
        ]);
        let f = findings(&a);
        assert_eq!(f[0].year, "FY2032");
        let said = |y: &str, t: &str| f.iter().any(|x| x.year == y && x.text.contains(t));
        assert!(said("FY2032", "from a profit to a loss") && said("FY2032", "Share count up 10.0%"), "{f:?}");
        assert!(said("FY2031", "First profit in the years shown") && said("FY2031", "Revenue rose 50%"));
        assert!(said("FY2032", "Revenue fell 7% after growing"));
        // A missing year in between is not compared across.
        let mut gap = a.clone();
        gap.years[0].end = "2028-12-31".into();
        assert!(findings(&gap).iter().all(|x| x.year == "FY2032"));
        let s = stretch(&a, 10).unwrap();
        // The year growth is measured from is not one of the years counted, though it made a loss.
        assert_eq!((s.years, s.loss_years, s.down_years), (2.0, 1, 1));
        assert!((s.revenue_growth.unwrap() - (1.4f64.sqrt() - 1.0)).abs() < 1e-9);
    }

    #[test]
    fn names_in_plain_words() {
        assert_eq!(part_name("zz:CloudAndAISegmentMember"), "Cloud and AI");
        assert_eq!(part_name("zz:XBoxGamesMember"), "X Box Games");
        assert_eq!(part_name("country:NZ"), "New Zealand");
        assert_eq!(part_name("us-gaap:NonUsMember"), "Outside the US");
        assert_eq!(part_name("zz:SegmentMember"), "Segment");
    }

    #[test]
    fn parts_that_add_up() {
        let a = made(2, &[("revenue", &[Some(100.0), Some(200.0)])]);
        let p = |axis, m: &str, y: i32, v: f64| PartFact { axis, profit: false, member: format!("zz:{m}Member"), end: d(&format!("{y}-12-31")), value: v };
        use Axis::*;
        let newest = vec![
            p(Division, "Widgets", 2031, 150.0),
            p(Division, "Gadgets", 2031, 50.0),
            // A total beside its pieces.
            p(Product, "Product", 2031, 180.0),
            p(Product, "Big", 2031, 100.0),
            p(Product, "Small", 2031, 80.0),
            p(Product, "Service", 2031, 20.0),
            // Regions that don't cover everything are not shown.
            p(Region, "North", 2031, 50.0),
            p(Region, "South", 2031, 30.0),
        ];
        let older = vec![p(Division, "Widgets", 2030, 60.0), p(Division, "Things", 2030, 40.0), p(Division, "Widgets", 2031, 1.0)];
        let s = splits(&a, &[newest, older]);
        assert_eq!(s.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Sales by division", "Sales by product"]);
        assert_eq!(s[0].parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Widgets", "Gadgets", "Things"]);
        assert_eq!(s[0].parts[0].values, [Some(60.0), Some(150.0)]);
        assert_eq!(s[1].parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Big", "Small", "Services"]);
    }
}

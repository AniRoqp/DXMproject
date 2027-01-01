// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What Robux cost: the packs Roblox sells to this PC right now, and what Premium costs in the App
//! Stores of other countries.
//!
//! Every number is read from Roblox's or Apple's own pages. Where there is none, none is shown.
//! Nothing here buys anything; the page only links to Roblox's own shop.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::api::{Call, WEB};
use crate::auth::data_dir;

pub const SHOP: &str = "https://www.roblox.com/upgrades/robux";
pub const REDEEM: &str = "https://www.roblox.com/redeem";
pub const TRANSACTIONS: &str = "https://www.roblox.com/transactions";
/// The free rates may be used as long as this is linked next to them.
pub const RATES_BY: &str = "https://www.exchangerate-api.com";

#[derive(Clone, PartialEq, Debug)]
pub struct Pack {
    pub robux: u64,
    /// What the same money buys in the phone app, when Roblox says so.
    pub in_app: Option<u64>,
    pub price: f64,
    pub currency: String,
}

impl Pack {
    /// Price of 100 Robux.
    pub fn per_hundred(&self) -> f64 {
        self.price * 100.0 / self.robux as f64
    }

    /// How much more this gives than the phone app, in percent.
    pub fn extra(&self) -> Option<f64> {
        self.in_app.filter(|n| *n > 0 && *n < self.robux).map(|n| (self.robux as f64 / n as f64 - 1.0) * 100.0)
    }
}

/// The packs for this PC's country, best value first.
pub fn fetch_packs() -> Result<Vec<Pack>, String> {
    let page = WEB.get(SHOP).call().map_err(|e| e.to_string()).and_then(|r| r.into_string().map_err(|e| e.to_string()));
    let mut packs = page.as_deref().ok().and_then(read_shop).unwrap_or_default();
    if packs.is_empty() {
        packs = read_products(&Call::get("premiumfeatures", "v1/products").json()?);
    }
    if packs.is_empty() {
        return Err("Roblox's shop page has changed, so its prices can't be read.".to_owned());
    }
    packs.sort_by(|a, b| a.per_hundred().total_cmp(&b.per_hundred()));
    Ok(packs)
}

/// The shop page carries its products as JSON in an attribute.
fn read_shop(html: &str) -> Option<Vec<Pack>> {
    let (_, rest) = html.split_once("data-buy-robux-page=\"")?;
    let (text, _) = rest.split_once('"')?;
    let text = text
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let v: Value = serde_json::from_str(&text).ok()?;
    let list = v["sections"].as_array()?.iter().flat_map(|s| s["products"].as_array().into_iter().flatten());
    // Numbers arrive as text, whole units apart from billionths.
    let whole = |v: &Value| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64());
    Some(
        list.filter_map(|p| {
            let money = &p["price"]["amount"];
            let price = whole(&money["units"]).unwrap_or(0) as f64 + money["nanos"].as_f64().unwrap_or(0.0) / 1e9;
            let pack = Pack {
                robux: whole(&p["robuxAmount"])?,
                in_app: whole(&p["nonPromotionalPlatformRobuxAmount"]),
                price,
                currency: money["currencyCode"].as_str()?.to_owned(),
            };
            (pack.robux > 0 && pack.price > 0.0).then_some(pack)
        })
        .collect(),
    )
}

fn read_products(v: &Value) -> Vec<Pack> {
    let list = v["products"].as_array().into_iter().flatten();
    list.filter(|p| p["premiumFeatureTypeName"] == "Robux" && p["isSubscriptionOnly"] != true)
        .filter_map(|p| {
            let pack = Pack {
                robux: p["robuxAmount"].as_u64()?,
                in_app: None,
                price: p["price"]["amount"].as_f64()?,
                currency: p["price"]["currency"]["currencyCode"].as_str()?.to_owned(),
            };
            (pack.robux > 0 && pack.price > 0.0).then_some(pack)
        })
        .collect()
}

/// Exchange rates of one day.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rates {
    /// Units of each currency for one baht.
    per_baht: BTreeMap<String, f64>,
    /// Day they are from, as the source writes it.
    pub day: String,
    until: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Rates {
    /// Today's, from disk when they were already fetched. The source changes them once a day.
    pub fn fetch() -> Result<Self, String> {
        let file = data_dir().join("rates.json");
        let saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).and_then(|v| Self::read(&v));
        if let Some(r) = saved.as_ref().filter(|r| r.until > now()) {
            return Ok(r.clone());
        }
        match Call::read("https://open.er-api.com/v6/latest/THB").json() {
            Ok(v) => {
                let r = Self::read(&v).ok_or("The exchange rates can't be read.")?;
                let _ = std::fs::write(&file, v.to_string());
                Ok(r)
            }
            // Yesterday's are still right to within a fraction of a percent, and say their day.
            Err(e) => saved.ok_or(e.text),
        }
    }

    fn read(v: &Value) -> Option<Self> {
        let list = v["rates"].as_object()?;
        let per_baht = list.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64().filter(|r| *r > 0.0)?))).collect();
        let day = v["time_last_update_utc"].as_str()?.split(" 00:").next()?.to_owned();
        Some(Self { per_baht, day, until: v["time_next_update_unix"].as_u64()? })
    }

    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        if from == to {
            return Some(amount);
        }
        Some(amount / self.per_baht.get(from)? * self.per_baht.get(to)?)
    }

    pub fn currencies(&self) -> impl Iterator<Item = &str> {
        self.per_baht.keys().map(String::as_str)
    }
}

/// "1,234.50 THB". Cents only where they matter.
pub fn money(amount: f64, currency: &str) -> String {
    let cents = (amount * 100.0).round() as u64;
    let whole = crate::api::format_commas(cents / 100);
    if cents % 100 == 0 || amount >= 10_000.0 {
        format!("{whole} {currency}")
    } else {
        format!("{whole}.{:02} {currency}", cents % 100)
    }
}

pub struct Country {
    pub name: &'static str,
    pub code: &'static str,
    /// What its App Store charges in.
    pub currency: &'static str,
    shipped: Option<[f64; 3]>,
}

const fn country(name: &'static str, code: &'static str, currency: &'static str, shipped: Option<[f64; 3]>) -> Country {
    Country { name, code, currency, shipped }
}

/// Robux a month of the three Premium plans.
pub const PLANS: [u64; 3] = [450, 1000, 2200];

/// The day the prices below were read.
const SHIPPED: &str = "2027-01-01";

/// Price of a month of each plan, as listed on the App Store page of the country.
#[rustfmt::skip]
pub static COUNTRIES: [Country; 27] = [
    country("Thailand", "TH", "THB", Some([199.0, 399.0, 699.0])),
    country("United States", "US", "USD", Some([4.99, 9.99, 19.99])),
    country("United Kingdom", "GB", "GBP", Some([4.99, 9.99, 19.99])),
    country("Japan", "JP", "JPY", Some([800.0, 1500.0, 3000.0])),
    country("South Korea", "KR", "KRW", Some([7700.0, 17000.0, 33000.0])),
    country("Philippines", "PH", "PHP", Some([299.0, 599.0, 1290.0])),
    country("Indonesia", "ID", "IDR", Some([99000.0, 199000.0, 399000.0])),
    country("Malaysia", "MY", "MYR", Some([22.9, 49.9, 99.9])),
    country("India", "IN", "INR", Some([499.0, 999.0, 1999.0])),
    country("Brazil", "BR", "BRL", Some([29.9, 59.9, 129.9])),
    country("Argentina", "AR", "USD", Some([4.99, 9.99, 19.99])),
    country("Mexico", "MX", "MXN", Some([99.0, 199.0, 399.0])),
    country("Egypt", "EG", "EGP", Some([299.99, 599.99, 1199.99])),
    country("Germany", "DE", "EUR", Some([5.99, 9.99, 22.99])),
    country("Singapore", "SG", "SGD", Some([6.98, 14.98, 29.98])),
    country("Australia", "AU", "AUD", Some([7.99, 14.99, 29.99])),
    country("Canada", "CA", "CAD", Some([6.99, 12.99, 24.99])),
    country("Taiwan", "TW", "TWD", Some([150.0, 320.0, 690.0])),
    country("Hong Kong", "HK", "HKD", Some([38.0, 88.0, 148.0])),
    country("South Africa", "ZA", "ZAR", Some([99.99, 199.99, 399.99])),
    country("Nigeria", "NG", "NGN", Some([7900.0, 14900.0, 29900.0])),
    country("Pakistan", "PK", "PKR", Some([1300.0, 2900.0, 4900.0])),
    country("Chile", "CL", "CLP", Some([5990.0, 9990.0, 22990.0])),
    country("Colombia", "CO", "COP", Some([19900.0, 39900.0, 79900.0])),
    country("Poland", "PL", "PLN", Some([24.99, 49.99, 99.99])),
    country("Vietnam", "VN", "VND", None),
    country("Türkiye", "TR", "TRY", None),
];

impl Country {
    pub fn page(&self) -> String {
        format!("https://apps.apple.com/{}/app/roblox/id431946152", self.code.to_lowercase())
    }

    /// Reads the three prices from the country's App Store page.
    pub fn read(&self) -> Result<[f64; 3], String> {
        let page = WEB.get(&self.page()).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
        read_store(&page).ok_or_else(|| "No prices on the page.".to_owned())
    }
}

fn read_store(html: &str) -> Option<[f64; 3]> {
    let mut out = [0.0; 3];
    for (i, plan) in PLANS.iter().enumerate() {
        let (_, rest) = html.split_once(&format!("\"leadingText\":\"Roblox Premium {plan} One Month\",\"trailingText\":\""))?;
        out[i] = read_price(rest.split_once('"')?.0)?;
    }
    Some(out)
}

/// The number in a price as shops write it: "$4.99", "Rp 99.000", "5,99 €", "₩7,700", "Rp 99rb".
fn read_price(text: &str) -> Option<f64> {
    let first = text.find(|c: char| c.is_ascii_digit())?;
    let last = text.rfind(|c: char| c.is_ascii_digit())?;
    let (number, after) = (&text[first..=last], &text[last + 1..]);
    // One or two digits after the last mark are cents; three are thousands.
    let cents = number.rfind(['.', ',']).filter(|i| number.len() - i - 1 <= 2);
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let value: f64 = match cents {
        Some(i) => format!("{}.{}", digits(&number[..i]), digits(&number[i..])).parse().ok()?,
        None => digits(number).parse().ok()?,
    };
    let thousand = ["ribu", "rb"].iter().any(|w| after.trim_start().starts_with(w));
    Some(if thousand { value * 1000.0 } else { value }).filter(|v| *v > 0.0)
}

/// Prices by country, with the day they were read.
#[derive(Clone, PartialEq, Debug)]
pub struct Stores {
    pub prices: Vec<Option<[f64; 3]>>,
    pub day: String,
}

impl Stores {
    /// The newest reading this PC made, or the one that came with the program.
    pub fn load() -> Self {
        let file = std::fs::read(data_dir().join("premium_prices.json")).ok();
        let saved = file.and_then(|b| serde_json::from_slice(&b).ok()).and_then(|v| Self::read(&v));
        // A newer program may bring newer prices than the file has. The days sort as text.
        saved.filter(|s| s.day.as_str() > SHIPPED).unwrap_or_else(|| Self {
            prices: COUNTRIES.iter().map(|c| c.shipped).collect(),
            day: SHIPPED.to_owned(),
        })
    }

    fn read(v: &Value) -> Option<Self> {
        let prices = COUNTRIES
            .iter()
            .map(|c| {
                let p = v["prices"][c.code].as_array()?;
                Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?])
            })
            .collect();
        Some(Self { prices, day: v["day"].as_str()?.to_owned() })
    }

    /// Reads every country's page again. Countries whose page can't be read lose their price
    /// rather than keeping one from another day.
    pub fn refresh() -> Result<Self, String> {
        let found = crate::api::par_map(&COUNTRIES, 6, Country::read);
        if found.iter().filter(|r| r.is_ok()).count() < COUNTRIES.len() / 2 {
            return Err(found.into_iter().find_map(Result::err).unwrap_or_default());
        }
        let new = Self { prices: found.into_iter().map(Result::ok).collect(), day: today() };
        let list: serde_json::Map<_, _> =
            COUNTRIES.iter().zip(&new.prices).filter_map(|(c, p)| Some((c.code.to_owned(), json!((*p)?)))).collect();
        let _ = std::fs::write(data_dir().join("premium_prices.json"), json!({ "day": new.day, "prices": list }).to_string());
        Ok(new)
    }

    /// Countries by price of a plan in one currency, cheapest first, those without a price last.
    pub fn ranking(&self, plan: usize, rates: &Rates, currency: &str) -> Vec<(usize, Option<f64>)> {
        let price = |(i, p): (usize, &Option<[f64; 3]>)| {
            (i, p.and_then(|p| rates.convert(p[plan.min(2)], COUNTRIES[i].currency, currency)))
        };
        let mut list: Vec<_> = self.prices.iter().enumerate().map(price).collect();
        list.sort_by(|a, b| a.1.unwrap_or(f64::INFINITY).total_cmp(&b.1.unwrap_or(f64::INFINITY)));
        list
    }
}

/// Today as 2027-01-31.
fn today() -> String {
    // Days to a date, after Howard Hinnant's "chrono-compatible low-level date algorithms".
    let z = (now() / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

/// What the Robux page has loaded.
#[derive(Default)]
pub struct Shelf {
    pub packs: Option<Result<Vec<Pack>, String>>,
    pub rates: Option<Result<Rates, String>>,
    pub stores: Option<Stores>,
    pub loading: bool,
    pub reading_stores: bool,
    pub plan: usize,
    pub find_currency: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP_PAGE: &str = r#"<div id="x" data-buy-robux-page="{&quot;sections&quot;:[{&quot;sectionType&quot;:&quot;A&quot;,&quot;products&quot;:[]},{&quot;products&quot;:[{&quot;robuxAmount&quot;:&quot;24000&quot;,&quot;nonPromotionalPlatformRobuxAmount&quot;:&quot;22500&quot;,&quot;price&quot;:{&quot;amount&quot;:{&quot;currencyCode&quot;:&quot;THB&quot;,&quot;units&quot;:&quot;8000&quot;,&quot;nanos&quot;:0}}},{&quot;robuxAmount&quot;:&quot;400&quot;,&quot;price&quot;:{&quot;amount&quot;:{&quot;currencyCode&quot;:&quot;USD&quot;,&quot;units&quot;:&quot;4&quot;,&quot;nanos&quot;:990000000}}}]}]}"></div>"#;

    fn rates() -> Rates {
        let v = json!({ "rates": { "THB": 1, "USD": 0.03, "JPY": 4.5, "BAD": 0 }, "time_last_update_utc": "Fri, 01 Jan 2027 00:02:31 +0000", "time_next_update_unix": 9 });
        Rates::read(&v).unwrap()
    }

    #[test]
    fn packs_come_from_the_shop_page() {
        let packs = read_shop(SHOP_PAGE).unwrap();
        assert_eq!(packs.len(), 2);
        assert_eq!((packs[0].robux, packs[0].in_app, packs[0].price), (24_000, Some(22_500), 8000.0));
        assert!((packs[1].price - 4.99).abs() < 1e-9 && packs[1].currency == "USD");
        assert!((packs[0].per_hundred() - 33.333).abs() < 0.01);
        assert!((packs[0].extra().unwrap() - 6.667).abs() < 0.01);
        assert_eq!(packs[1].extra(), None);
        assert!(read_shop("<html>changed</html>").is_none());
    }

    #[test]
    fn packs_come_from_the_product_list_too() {
        let p = |kind: &str, only: bool| json!({ "robuxAmount": 1500, "premiumFeatureTypeName": kind, "isSubscriptionOnly": only, "price": { "amount": 499, "currency": { "currencyCode": "THB" } } });
        let packs = read_products(&json!({ "products": [p("Robux", false), p("Subscription", false), p("Robux", true)] }));
        assert_eq!(packs, [Pack { robux: 1500, in_app: None, price: 499.0, currency: "THB".to_owned() }]);
    }

    #[test]
    fn money_converts_both_ways_and_never_guesses() {
        let r = rates();
        assert_eq!(r.day, "Fri, 01 Jan 2027");
        assert!((r.convert(100.0, "THB", "USD").unwrap() - 3.0).abs() < 1e-9);
        assert!((r.convert(3.0, "USD", "JPY").unwrap() - 450.0).abs() < 1e-9);
        assert_eq!(r.convert(5.0, "THB", "XXX"), None);
        assert_eq!(r.convert(5.0, "THB", "BAD"), None);
        assert_eq!(money(1234.5, "THB"), "1,234.50 THB");
        assert_eq!(money(499.0, "THB"), "499 THB");
        assert_eq!(money(4.999, "USD"), "5 USD");
        assert_eq!(money(399_000.4, "IDR"), "399,000 IDR");
    }

    #[test]
    fn prices_are_read_the_way_each_country_writes_them() {
        for (text, want) in [
            ("฿199.00", 199.0),
            ("$4.99", 4.99),
            ("$19.99", 19.99),
            ("£4.99", 4.99),
            ("£19.99", 19.99),
            ("¥800", 800.0),
            ("¥1,500", 1500.0),
            ("￦7,700", 7700.0),
            ("￦17,000", 17000.0),
            ("₱\u{a0}299.00", 299.0),
            ("₱\u{a0}1,290.00", 1290.0),
            ("Rp\u{a0}99ribu", 99000.0),
            ("Rp\u{a0}199ribu", 199000.0),
            ("RM22.90", 22.9),
            ("₹\u{a0}499", 499.0),
            ("₹\u{a0}1,999", 1999.0),
            ("R$\u{a0}29,90", 29.9),
            ("R$\u{a0}129,90", 129.9),
            ("USD\u{a0}4.99", 4.99),
            ("USD\u{a0}19.99", 19.99),
            ("$199.00", 199.0),
            ("EGP\u{a0}299.99", 299.99),
            ("EGP\u{a0}1,199.99", 1199.99),
            ("5,99\u{a0}€", 5.99),
            ("22,99\u{a0}€", 22.99),
            ("S$\u{a0}6.98", 6.98),
            ("S$\u{a0}29.98", 29.98),
            ("HK$\u{a0}38.00", 38.0),
            ("HK$\u{a0}148.00", 148.0),
            ("R99.99", 99.99),
            ("R199.99", 199.99),
            ("₦\u{a0}7,900.00", 7900.0),
            ("₦\u{a0}29,900.00", 29900.0),
            ("Rs\u{a0}1,300.00", 1300.0),
            ("$5.990", 5990.0),
            ("$22.990", 22990.0),
            ("$\u{a0}19.900,00", 19900.0),
            ("24,99\u{a0}zł", 24.99),
            ("1.299,90 €", 1299.9),
            ("Rp 99rb", 99_000.0),
        ] {
            assert_eq!(read_price(text), Some(want), "{text}");
        }
        assert_eq!(read_price("Free"), None);
    }

    #[test]
    fn store_pages_need_all_three_plans() {
        let row = |plan: u64, price: &str| format!(r#"{{"$kind":"textPair","leadingText":"Roblox Premium {plan} One Month","trailingText":"{price}"}}"#);
        let page = [row(450, "฿199.00"), row(1000, "฿399.00"), row(2200, "฿699.00")].concat();
        assert_eq!(read_store(&page), Some([199.0, 399.0, 699.0]));
        assert_eq!(read_store(&page.replace("2200", "9")), None);
    }

    #[test]
    fn countries_rank_cheapest_first_and_unknown_last() {
        let mut s = Stores { prices: vec![None; COUNTRIES.len()], day: String::new() };
        let at = |code: &str| COUNTRIES.iter().position(|c| c.code == code).unwrap();
        s.prices[at("TH")] = Some([199.0, 399.0, 699.0]);
        s.prices[at("US")] = Some([4.99, 9.99, 19.99]);
        s.prices[at("DE")] = Some([1.0, 1.0, 1.0]);
        let order: Vec<_> = s.ranking(2, &rates(), "USD").into_iter().take(3).map(|(i, p)| (COUNTRIES[i].code, p.is_some())).collect();
        assert_eq!(order[..2], [("US", true), ("TH", true)]);
        assert!(!order[2].1, "no rate for the euro here, so no price");
    }

    #[test]
    fn today_is_a_date() {
        let t = today();
        assert!(t.len() == 10 && t.as_str() >= SHIPPED && &t[4..5] == "-", "{t}");
    }
}

//! Streaming parser for NSE Clearing SPAN files (CME SPAN XML, fileFormat 4.00).
//!
//! A port of marginism's `parser.py`. The settlement file is about 50 MB with
//! over two million risk array values, so it is read as a stream of XML events
//! with `quick-xml` and never held as a tree. Element values are taken from
//! direct children only, as ElementTree's `find` does, so the `pfCode` inside an
//! `undPf` block or the `cId` inside `undC` never overwrite the contract's own.
//!
//! The input is untrusted: a zip is searched for its first `.spn` entry only,
//! sizes are capped, and every problem becomes an error instead of a panic.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use super::model::{
    CalendarSpread, Commodity, Contract, ContractKind, OptionKind, SCENARIOS, SpanFile, SpreadLeg,
    parse_period,
};

/// Largest SPAN XML accepted, compressed or not.
pub const MAX_SPN_BYTES: u64 = 1 << 30;

/// Longest text read from one element. Every SPAN value is a short number or
/// code (the longest in NSE's file is a 42 character name), so anything far
/// longer is a damaged or hostile file and is refused instead of copied.
const MAX_VALUE_BYTES: usize = 1024;

pub const NOT_SPAN: &str = "This is not a SPAN file";

/// Reads a SPAN file from disk: a zip archive holding a `.spn` file, or the `.spn` file itself.
pub fn read_span_path(path: &Path) -> Result<SpanFile> {
    parse_span_bytes(&read_span_input(path)?)
}

/// The bytes of a file chosen as a SPAN file, refusing anything over 1 GiB.
pub fn read_span_input(path: &Path) -> Result<Vec<u8>> {
    let meta =
        std::fs::metadata(path).with_context(|| format!("Could not open {}", path.display()))?;
    if !meta.is_file() {
        bail!("{} is not a file", path.display());
    }
    if meta.len() > MAX_SPN_BYTES {
        bail!("The file is larger than 1 GiB, too large for a SPAN file");
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_SPN_BYTES + 1).read_to_end(&mut bytes))
        .with_context(|| format!("Could not read {}", path.display()))?;
    if bytes.len() as u64 > MAX_SPN_BYTES {
        bail!("The file is larger than 1 GiB, too large for a SPAN file");
    }
    Ok(bytes)
}

/// Parses a zip archive holding a `.spn` file, or `.spn` XML.
pub fn parse_span_bytes(bytes: &[u8]) -> Result<SpanFile> {
    if bytes.starts_with(b"PK") {
        parse_xml_bytes(&extract_spn(bytes)?)
    } else {
        parse_xml_bytes(bytes)
    }
}

/// The content of the first entry whose name ends in `.spn`. Entry paths are
/// never used for anything but that test, and the size is capped. Other
/// entries are never opened, so one that cannot be read (an encrypted readme,
/// say) does not matter.
pub fn extract_spn(zip_bytes: &[u8]) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|_| anyhow!("The file is not a valid zip archive"))?;
    for index in 0..archive.len() {
        // The central directory alone says what an entry is; nothing is read yet.
        let is_spn = archive.by_index_data(index).is_ok_and(|entry| {
            !entry.is_dir() && entry.name_raw().to_ascii_lowercase().ends_with(b".spn")
        });
        if !is_spn {
            continue;
        }
        let entry = archive
            .by_index(index)
            .context("Could not read the zip archive")?;
        let claimed = entry.size().min(128 << 20) as usize;
        let mut content = Vec::with_capacity(claimed);
        entry
            .take(MAX_SPN_BYTES + 1)
            .read_to_end(&mut content)
            .context("Could not unzip the SPAN file")?;
        if content.len() as u64 > MAX_SPN_BYTES {
            bail!("The SPAN file in the zip is larger than 1 GiB");
        }
        return Ok(content);
    }
    bail!("The zip holds no .spn file")
}

/// Parses SPAN XML given as bytes.
pub fn parse_xml_bytes(bytes: &[u8]) -> Result<SpanFile> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'<') {
        bail!(NOT_SPAN);
    }
    // SPAN XML is plain ASCII. Bytes that are not even UTF-8 are refused, not
    // decoded lossily: that would copy the file and triple each bad byte.
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            let head = &bytes[..err.valid_up_to().min(64 * 1024)];
            if head.windows(b"<spanFile".len()).any(|w| w == b"<spanFile") {
                bail!(
                    "The SPAN file is damaged: byte {} is not text",
                    err.valid_up_to()
                );
            }
            bail!(NOT_SPAN);
        }
    };
    parse_xml(text)
}

/// Parses SPAN XML.
pub fn parse_xml(xml: &str) -> Result<SpanFile> {
    let mut reader = Reader::from_str(xml);
    let mut parser = Parser::default();
    loop {
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(err) => {
                if !parser.root_seen {
                    bail!(NOT_SPAN);
                }
                bail!(
                    "The SPAN file is damaged: the XML breaks near byte {} ({err})",
                    reader.error_position()
                );
            }
        };
        match event {
            Event::Start(e) => parser.start(tag_of(e.local_name().as_ref()))?,
            Event::Empty(e) => {
                parser.start(tag_of(e.local_name().as_ref()))?;
                parser.end()?;
            }
            Event::End(_) => parser.end()?,
            Event::Text(t) if parser.collecting => parser.push_text(&t)?,
            Event::CData(t) if parser.collecting => parser.push_text(&t)?,
            Event::GeneralRef(r) if parser.collecting => {
                if let Some(ch) = r.resolve_char_ref().ok().flatten() {
                    parser.push_text(ch.encode_utf8(&mut [0; 4]))?;
                } else if let Some(value) = quick_xml::escape::resolve_predefined_entity(&r) {
                    parser.push_text(value)?;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    parser.finish()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tag {
    SpanFile,
    FileFormat,
    Created,
    Date,
    IsSetl,
    Ec,
    PhyPf,
    FutPf,
    OopPf,
    Series,
    Phy,
    Fut,
    Opt,
    Ra,
    A,
    D,
    PfCode,
    PfId,
    Cvf,
    CId,
    Pe,
    P,
    V,
    O,
    K,
    CcDef,
    Cc,
    Name,
    Currency,
    SomMeth,
    SpotMeth,
    RiskExponent,
    SomTiers,
    Tier,
    Rate,
    Val,
    DSpread,
    Spread,
    ChargeMeth,
    PLeg,
    Rs,
    I,
    /// Anything else, and known elements found where they mean nothing.
    Other,
}

fn tag_of(name: &str) -> Tag {
    match name {
        "a" => Tag::A,
        "d" => Tag::D,
        "p" => Tag::P,
        "v" => Tag::V,
        "o" => Tag::O,
        "k" => Tag::K,
        "i" => Tag::I,
        "ra" => Tag::Ra,
        "pe" => Tag::Pe,
        "cc" => Tag::Cc,
        "rs" => Tag::Rs,
        "cId" => Tag::CId,
        "cvf" => Tag::Cvf,
        "opt" => Tag::Opt,
        "fut" => Tag::Fut,
        "phy" => Tag::Phy,
        "val" => Tag::Val,
        "pfId" => Tag::PfId,
        "rate" => Tag::Rate,
        "tier" => Tag::Tier,
        "name" => Tag::Name,
        "date" => Tag::Date,
        "ec" => Tag::Ec,
        "pLeg" => Tag::PLeg,
        "phyPf" => Tag::PhyPf,
        "futPf" => Tag::FutPf,
        "oopPf" => Tag::OopPf,
        "ccDef" => Tag::CcDef,
        "pfCode" => Tag::PfCode,
        "series" => Tag::Series,
        "spread" => Tag::Spread,
        "isSetl" => Tag::IsSetl,
        "created" => Tag::Created,
        "dSpread" => Tag::DSpread,
        "somMeth" => Tag::SomMeth,
        "currency" => Tag::Currency,
        "spotMeth" => Tag::SpotMeth,
        "somTiers" => Tag::SomTiers,
        "spanFile" => Tag::SpanFile,
        "fileFormat" => Tag::FileFormat,
        "chargeMeth" => Tag::ChargeMeth,
        "riskExponent" => Tag::RiskExponent,
        _ => Tag::Other,
    }
}

/// Elements whose text is read.
fn is_leaf(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::FileFormat
            | Tag::Created
            | Tag::Date
            | Tag::IsSetl
            | Tag::Ec
            | Tag::A
            | Tag::D
            | Tag::PfCode
            | Tag::PfId
            | Tag::Cvf
            | Tag::CId
            | Tag::Pe
            | Tag::P
            | Tag::V
            | Tag::O
            | Tag::K
            | Tag::Cc
            | Tag::Name
            | Tag::Currency
            | Tag::SomMeth
            | Tag::SpotMeth
            | Tag::RiskExponent
            | Tag::Val
            | Tag::Spread
            | Tag::ChargeMeth
            | Tag::Rs
            | Tag::I
    )
}

/// A number as marginism's `_f` reads it: `None` when empty or unreadable.
/// NaN, infinities and overflowing values such as 1e999 count as unreadable.
fn number(text: &str) -> Option<f64> {
    if text.is_empty() {
        None
    } else {
        text.parse::<f64>().ok().filter(|value| value.is_finite())
    }
}

/// A value that must be a finite number when it is there at all: `None` when
/// empty, an error naming `what` when unreadable.
fn required_number(text: &str, what: &str) -> Result<Option<f64>> {
    if text.is_empty() {
        return Ok(None);
    }
    number(text).map(Some).ok_or_else(|| {
        anyhow!(
            "The SPAN file has an unreadable {what} \"{}\"",
            shorten(text)
        )
    })
}

/// Text quoted in an error, cut to a readable length.
fn shorten(text: &str) -> String {
    const MAX: usize = 40;
    match text.char_indices().nth(MAX) {
        Some((cut, _)) => format!("{}...", &text[..cut]),
        None => text.to_string(),
    }
}

/// An integer as marginism's `_i` reads it, 0 when empty or unreadable.
fn integer(text: &str) -> i64 {
    text.parse().unwrap_or(0)
}

/// Keeps the first value only, as `find` returns the first matching child.
fn first<T>(slot: &mut Option<T>, value: impl FnOnce() -> T) {
    if slot.is_none() {
        *slot = Some(value());
    }
}

/// A string as marginism's `_text(el, default)` reads it. The outer `None` is a
/// missing element and the inner `None` an element without any text: both give
/// the default. Otherwise the trimmed text counts, even when it is empty
/// because the element held only whitespace (ElementTree's text is then not
/// None), so `<chargeMeth> </chargeMeth>` is an unknown method, not F.
fn text_or(value: Option<Option<String>>, default: &str) -> String {
    value.flatten().unwrap_or_else(|| default.to_string())
}

/// The text of an element for [`text_or`]: `None` when it held no text at all.
fn element_text(text: &str, has_text: bool) -> Option<String> {
    has_text.then(|| text.to_string())
}

#[derive(Default)]
struct RaBuilder {
    values: [f64; SCENARIOS],
    count: usize,
    composite_delta: Option<Option<f64>>,
}

struct ContractBuilder {
    kind: Tag,
    contract_id: Option<String>,
    expiry: Option<String>,
    price: Option<Option<f64>>,
    delta: Option<Option<f64>>,
    volatility: Option<Option<f64>>,
    cvf: Option<Option<f64>>,
    option_type: Option<String>,
    strike: Option<Option<f64>>,
    ra: Option<RaBuilder>,
}

impl ContractBuilder {
    fn new(kind: Tag) -> Self {
        Self {
            kind,
            contract_id: None,
            expiry: None,
            price: None,
            delta: None,
            volatility: None,
            cvf: None,
            option_type: None,
            strike: None,
            ra: None,
        }
    }
}

/// A contract waiting for its portfolio to end, when its cvf can be resolved.
struct Pending {
    contract: Contract,
    own_cvf: Option<f64>,
    series_cvf: Option<f64>,
}

struct PfBuilder {
    kind: Tag,
    code: Option<String>,
    pf_id: Option<String>,
    cvf: Option<Option<f64>>,
    contracts: Vec<Pending>,
    first_phy_price: Option<f64>,
}

struct SeriesBuilder {
    start: usize,
    expiry: Option<String>,
    cvf: Option<Option<f64>>,
}

#[derive(Default)]
struct CcBuilder {
    code: Option<String>,
    name: Option<String>,
    currency: Option<Option<String>>,
    som_method: Option<Option<String>>,
    spot_method: Option<Option<String>>,
    risk_exponent: Option<Option<f64>>,
    som_rate: f64,
    som_tiers_seen: bool,
    rate_val_seen: bool,
    spreads: Vec<CalendarSpread>,
}

#[derive(Default)]
struct SpreadBuilder {
    priority: Option<String>,
    charge_method: Option<Option<String>>,
    rate_seen: bool,
    rate: Option<Option<f64>>,
    legs: Vec<SpreadLeg>,
}

#[derive(Default)]
struct LegBuilder {
    cc: Option<String>,
    expiry: Option<String>,
    side: Option<String>,
    ratio: Option<Option<f64>>,
}

#[derive(Default)]
struct Parser {
    stack: Vec<Tag>,
    text: String,
    collecting: bool,
    root_seen: bool,
    file: SpanFile,
    date_seen: bool,
    ec_seen: bool,
    pf: Option<PfBuilder>,
    series: Option<SeriesBuilder>,
    contract: Option<ContractBuilder>,
    cc: Option<CcBuilder>,
    spread: Option<SpreadBuilder>,
    leg: Option<LegBuilder>,
    futures: HashMap<String, Vec<Contract>>,
    options: HashMap<String, Vec<Contract>>,
    physicals: HashMap<String, Vec<Contract>>,
    spot: HashMap<String, f64>,
    ccdefs: HashMap<String, Commodity>,
}

impl Parser {
    /// Adds text to the value being read, refusing values far longer than any
    /// SPAN value.
    fn push_text(&mut self, text: &str) -> Result<()> {
        if self.text.len() + text.len() > MAX_VALUE_BYTES {
            bail!(
                "The SPAN file is damaged: it holds a value longer than {MAX_VALUE_BYTES} characters"
            );
        }
        self.text.push_str(text);
        Ok(())
    }

    fn parent(&self, up: usize) -> Option<Tag> {
        self.stack
            .len()
            .checked_sub(up)
            .and_then(|i| self.stack.get(i))
            .copied()
    }

    fn start(&mut self, tag: Tag) -> Result<()> {
        if !self.root_seen {
            if tag != Tag::SpanFile {
                bail!(NOT_SPAN);
            }
            self.root_seen = true;
        }
        let parent = self.parent(1);
        let tag = match tag {
            Tag::PhyPf | Tag::FutPf | Tag::OopPf if self.pf.is_none() && self.cc.is_none() => {
                self.pf = Some(PfBuilder {
                    kind: tag,
                    code: None,
                    pf_id: None,
                    cvf: None,
                    contracts: Vec::new(),
                    first_phy_price: None,
                });
                tag
            }
            Tag::Series if parent == Some(Tag::OopPf) && self.series.is_none() => {
                let start = self.pf.as_ref().map_or(0, |pf| pf.contracts.len());
                self.series = Some(SeriesBuilder {
                    start,
                    expiry: None,
                    cvf: None,
                });
                tag
            }
            Tag::Phy if parent == Some(Tag::PhyPf) && self.contract.is_none() => {
                self.contract = Some(ContractBuilder::new(tag));
                tag
            }
            Tag::Fut if parent == Some(Tag::FutPf) && self.contract.is_none() => {
                self.contract = Some(ContractBuilder::new(tag));
                tag
            }
            Tag::Opt if parent == Some(Tag::Series) && self.contract.is_none() => {
                self.contract = Some(ContractBuilder::new(tag));
                tag
            }
            Tag::Ra if matches!(parent, Some(Tag::Phy | Tag::Fut | Tag::Opt)) => {
                match self.contract.as_mut() {
                    // Only the first risk array of a contract counts.
                    Some(c) if c.ra.is_none() => {
                        c.ra = Some(RaBuilder::default());
                        tag
                    }
                    _ => Tag::Other,
                }
            }
            Tag::CcDef if self.cc.is_none() && self.pf.is_none() => {
                self.cc = Some(CcBuilder::default());
                tag
            }
            Tag::SomTiers if parent == Some(Tag::CcDef) => match self.cc.as_mut() {
                Some(cc) if !cc.som_tiers_seen => {
                    cc.som_tiers_seen = true;
                    tag
                }
                _ => Tag::Other,
            },
            Tag::Tier if parent == Some(Tag::SomTiers) => tag,
            Tag::Rate if parent == Some(Tag::Tier) && self.parent(2) == Some(Tag::SomTiers) => {
                if let Some(cc) = self.cc.as_mut() {
                    cc.rate_val_seen = false;
                }
                tag
            }
            Tag::DSpread if parent == Some(Tag::CcDef) && self.spread.is_none() => {
                self.spread = Some(SpreadBuilder::default());
                tag
            }
            Tag::Rate if parent == Some(Tag::DSpread) => match self.spread.as_mut() {
                Some(spread) if !spread.rate_seen => {
                    spread.rate_seen = true;
                    tag
                }
                _ => Tag::Other,
            },
            Tag::PLeg if parent == Some(Tag::DSpread) && self.leg.is_none() => {
                self.leg = Some(LegBuilder::default());
                tag
            }
            Tag::PhyPf
            | Tag::FutPf
            | Tag::OopPf
            | Tag::Series
            | Tag::Phy
            | Tag::Fut
            | Tag::Opt
            | Tag::Ra
            | Tag::CcDef
            | Tag::SomTiers
            | Tag::Tier
            | Tag::Rate
            | Tag::DSpread
            | Tag::PLeg => Tag::Other,
            other => other,
        };
        self.stack.push(tag);
        self.collecting = is_leaf(tag);
        if self.collecting {
            self.text.clear();
        }
        Ok(())
    }

    fn end(&mut self) -> Result<()> {
        let Some(tag) = self.stack.pop() else {
            bail!(NOT_SPAN);
        };
        self.collecting = false;
        if is_leaf(tag) {
            let raw = std::mem::take(&mut self.text);
            let result = self.leaf(tag, raw.trim(), !raw.is_empty());
            self.text = raw;
            return result;
        }
        match tag {
            Tag::Phy | Tag::Fut | Tag::Opt => self.end_contract(),
            Tag::Series => self.end_series(),
            Tag::PhyPf | Tag::FutPf | Tag::OopPf => {
                self.end_pf();
                Ok(())
            }
            Tag::PLeg => {
                if let (Some(leg), Some(spread)) = (self.leg.take(), self.spread.as_mut()) {
                    spread.legs.push(SpreadLeg {
                        cc: leg.cc.unwrap_or_default(),
                        expiry: leg.expiry.as_deref().and_then(parse_period).unwrap_or(0),
                        side: leg.side.unwrap_or_default(),
                        ratio: leg.ratio.flatten().unwrap_or(1.0),
                    });
                }
                Ok(())
            }
            Tag::DSpread => {
                if let (Some(spread), Some(cc)) = (self.spread.take(), self.cc.as_mut()) {
                    cc.spreads.push(CalendarSpread {
                        priority: spread.priority.as_deref().map_or(0, integer),
                        charge_method: text_or(spread.charge_method, "F"),
                        rate: spread.rate.flatten().unwrap_or(0.0),
                        legs: spread.legs,
                    });
                }
                Ok(())
            }
            Tag::CcDef => {
                self.end_ccdef();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Reads the trimmed `text` of a leaf element; `has_text` is false when the
    /// element held no characters at all (not even whitespace).
    fn leaf(&mut self, tag: Tag, text: &str, has_text: bool) -> Result<()> {
        let parent = self.parent(1);
        match tag {
            // Header values, wherever they appear, as marginism reads them.
            Tag::FileFormat => self.file.file_format = text.to_string(),
            Tag::Created => self.file.created = text.to_string(),
            Tag::IsSetl => self.file.is_settlement = matches!(text, "1" | "true" | "True"),
            Tag::Date if !self.date_seen => {
                self.date_seen = true;
                self.file.business_date = text.to_string();
            }
            Tag::Ec if !self.ec_seen => {
                self.ec_seen = true;
                self.file.clearing_org = text.to_string();
            }
            Tag::A if parent == Some(Tag::Ra) => {
                // NaN would make the scan risk 0 without a word, so only finite numbers pass.
                let value = number(text).ok_or_else(|| {
                    anyhow!(
                        "The SPAN file has an unreadable risk array value \"{}\"",
                        shorten(text)
                    )
                })?;
                if let Some(ra) = self.contract.as_mut().and_then(|c| c.ra.as_mut()) {
                    if ra.count < SCENARIOS {
                        ra.values[ra.count] = value;
                    }
                    ra.count += 1;
                }
            }
            Tag::D if parent == Some(Tag::Ra) => {
                if let Some(ra) = self.contract.as_mut().and_then(|c| c.ra.as_mut()) {
                    first(&mut ra.composite_delta, || number(text));
                }
            }
            _ if matches!(parent, Some(Tag::Phy | Tag::Fut | Tag::Opt)) => {
                if let Some(c) = self.contract.as_mut() {
                    match tag {
                        Tag::CId => first(&mut c.contract_id, || text.to_string()),
                        Tag::Pe => first(&mut c.expiry, || text.to_string()),
                        // A price feeds the premium and the exposure margin, so
                        // an unreadable one is an error rather than a silent 0.
                        Tag::P if c.price.is_none() => {
                            c.price = Some(required_number(text, "price")?);
                        }
                        Tag::D => first(&mut c.delta, || number(text)),
                        Tag::V => first(&mut c.volatility, || number(text)),
                        Tag::Cvf => first(&mut c.cvf, || number(text)),
                        Tag::O => first(&mut c.option_type, || text.to_string()),
                        Tag::K => first(&mut c.strike, || number(text)),
                        _ => {}
                    }
                }
            }
            _ if parent == Some(Tag::Series) => {
                if let Some(s) = self.series.as_mut() {
                    match tag {
                        Tag::Pe => first(&mut s.expiry, || text.to_string()),
                        Tag::Cvf => first(&mut s.cvf, || number(text)),
                        _ => {}
                    }
                }
            }
            _ if matches!(parent, Some(Tag::PhyPf | Tag::FutPf | Tag::OopPf)) => {
                if let Some(pf) = self.pf.as_mut() {
                    match tag {
                        Tag::PfCode => first(&mut pf.code, || text.to_string()),
                        Tag::PfId => first(&mut pf.pf_id, || text.to_string()),
                        Tag::Cvf => first(&mut pf.cvf, || number(text)),
                        _ => {}
                    }
                }
            }
            _ if parent == Some(Tag::CcDef) => {
                if let Some(cc) = self.cc.as_mut() {
                    match tag {
                        Tag::Cc => first(&mut cc.code, || text.to_string()),
                        Tag::Name => first(&mut cc.name, || text.to_string()),
                        Tag::Currency => {
                            first(&mut cc.currency, || element_text(text, has_text));
                        }
                        Tag::SomMeth => {
                            first(&mut cc.som_method, || element_text(text, has_text));
                        }
                        Tag::SpotMeth => {
                            first(&mut cc.spot_method, || element_text(text, has_text));
                        }
                        Tag::RiskExponent => first(&mut cc.risk_exponent, || number(text)),
                        _ => {}
                    }
                }
            }
            Tag::Val if parent == Some(Tag::Rate) => match self.parent(2) {
                Some(Tag::Tier) => {
                    // Short option minimum: the last non-zero rate across the tiers.
                    if let Some(cc) = self.cc.as_mut()
                        && !cc.rate_val_seen
                    {
                        cc.rate_val_seen = true;
                        let value = number(text).unwrap_or(0.0);
                        if value != 0.0 {
                            cc.som_rate = value;
                        }
                    }
                }
                Some(Tag::DSpread) => {
                    if let Some(spread) = self.spread.as_mut() {
                        first(&mut spread.rate, || number(text));
                    }
                }
                _ => {}
            },
            _ if parent == Some(Tag::DSpread) => {
                if let Some(spread) = self.spread.as_mut() {
                    match tag {
                        Tag::Spread => first(&mut spread.priority, || text.to_string()),
                        Tag::ChargeMeth => {
                            first(&mut spread.charge_method, || element_text(text, has_text));
                        }
                        _ => {}
                    }
                }
            }
            _ if parent == Some(Tag::PLeg) => {
                if let Some(leg) = self.leg.as_mut() {
                    match tag {
                        Tag::Cc => first(&mut leg.cc, || text.to_string()),
                        Tag::Pe => first(&mut leg.expiry, || text.to_string()),
                        Tag::Rs => first(&mut leg.side, || text.to_string()),
                        Tag::I => first(&mut leg.ratio, || number(text)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_contract(&mut self) -> Result<()> {
        let Some(c) = self.contract.take() else {
            return Ok(());
        };
        let Some(pf) = self.pf.as_mut() else {
            return Ok(());
        };
        let price = c.price.flatten().unwrap_or(0.0);
        if c.kind == Tag::Phy && pf.first_phy_price.is_none() {
            // The commodity's underlying price is the first physical's price.
            pf.first_phy_price = Some(price);
        }
        // Contracts without a risk array cannot be margined (physicals
        // sometimes carry only a scan rate).
        let Some(ra) = c.ra else {
            return Ok(());
        };
        if ra.count != SCENARIOS {
            bail!(
                "The SPAN file has a risk array with {} values instead of {SCENARIOS}",
                ra.count
            );
        }
        let (kind, expiry) = match c.kind {
            Tag::Fut => {
                let expiry = c.expiry.as_deref().and_then(parse_period).ok_or_else(|| {
                    anyhow!("The SPAN file has a futures contract with an unreadable expiry")
                })?;
                (ContractKind::Future, expiry)
            }
            Tag::Opt => {
                let Some(kind) = c.option_type.as_deref().and_then(OptionKind::parse) else {
                    // An option that is neither a call nor a put can never be matched.
                    return Ok(());
                };
                // The series sets the expiry when it ends.
                (ContractKind::Option(kind), 0)
            }
            _ => (
                ContractKind::Physical,
                c.expiry.as_deref().and_then(parse_period).unwrap_or(0),
            ),
        };
        let default_delta = if kind == ContractKind::Future {
            1.0
        } else {
            0.0
        };
        pf.contracts.push(Pending {
            contract: Contract {
                kind,
                pf_id: pf.pf_id.as_deref().map_or(0, integer),
                contract_id: c.contract_id.as_deref().map_or(0, integer),
                expiry,
                strike: c.strike.flatten().unwrap_or(0.0),
                price,
                delta: c.delta.flatten().unwrap_or(default_delta),
                volatility: c.volatility.flatten().unwrap_or(0.0),
                cvf: 1.0,
                risk: ra.values,
                composite_delta: ra.composite_delta.flatten().unwrap_or(0.0),
            },
            own_cvf: c.cvf.flatten(),
            series_cvf: None,
        });
        Ok(())
    }

    fn end_series(&mut self) -> Result<()> {
        let Some(series) = self.series.take() else {
            return Ok(());
        };
        let Some(pf) = self.pf.as_mut() else {
            return Ok(());
        };
        if pf.contracts.len() == series.start {
            return Ok(());
        }
        let expiry = series
            .expiry
            .as_deref()
            .and_then(parse_period)
            .ok_or_else(|| {
                anyhow!("The SPAN file has an option series with an unreadable expiry")
            })?;
        let cvf = series.cvf.flatten();
        for pending in &mut pf.contracts[series.start..] {
            pending.contract.expiry = expiry;
            pending.series_cvf = cvf;
        }
        Ok(())
    }

    fn end_pf(&mut self) {
        let Some(pf) = self.pf.take() else {
            return;
        };
        let code = pf.code.unwrap_or_default();
        if code.is_empty() {
            return;
        }
        let pf_cvf = pf.cvf.flatten();
        let contracts = pf.contracts.into_iter().map(|p| {
            let mut contract = p.contract;
            contract.cvf = p.own_cvf.or(p.series_cvf).or(pf_cvf).unwrap_or(1.0);
            contract
        });
        let target = match pf.kind {
            Tag::FutPf => &mut self.futures,
            Tag::OopPf => &mut self.options,
            _ => {
                if let Some(price) = pf.first_phy_price {
                    self.spot.insert(code.clone(), price);
                }
                &mut self.physicals
            }
        };
        target.entry(code).or_default().extend(contracts);
    }

    fn end_ccdef(&mut self) {
        let Some(cc) = self.cc.take() else {
            return;
        };
        let code = cc.code.unwrap_or_default();
        if code.is_empty() {
            return;
        }
        let mut commodity = Commodity::new(code.clone());
        commodity.name = cc.name.unwrap_or_default();
        commodity.currency = text_or(cc.currency, "INR");
        commodity.som_method = text_or(cc.som_method, "GROSS");
        commodity.spot_method = text_or(cc.spot_method, "NORMAL");
        commodity.risk_exponent = cc.risk_exponent.flatten().unwrap_or(0.0);
        commodity.som_rate = cc.som_rate;
        commodity.spreads = cc.spreads;
        commodity.spreads.sort_by_key(|s| s.priority);
        self.ccdefs.insert(code, commodity);
    }

    fn finish(mut self) -> Result<SpanFile> {
        if !self.root_seen {
            bail!(NOT_SPAN);
        }
        if !self.stack.is_empty() {
            bail!("The SPAN file is incomplete: it ends before the XML is closed");
        }
        let codes: HashSet<String> = self
            .ccdefs
            .keys()
            .chain(self.futures.keys())
            .chain(self.options.keys())
            .chain(self.physicals.keys())
            .cloned()
            .collect();
        for code in codes {
            let mut commodity = self
                .ccdefs
                .remove(&code)
                .unwrap_or_else(|| Commodity::new(code.clone()));
            commodity.futures = self.futures.remove(&code).unwrap_or_default();
            commodity.options = self.options.remove(&code).unwrap_or_default();
            commodity.physicals = self.physicals.remove(&code).unwrap_or_default();
            commodity.underlying_price = self.spot.get(&code).copied().unwrap_or(0.0);
            commodity.index_options();
            self.file.commodities.insert(code.to_uppercase(), commodity);
        }
        if self.file.future_count() + self.file.option_count() == 0 {
            bail!("The SPAN file holds no futures or options");
        }
        Ok(self.file)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// A small SPAN file shaped like NSE's: nested blocks that reuse element
    /// names (undPf, undC, scanRate, interSpreads) must not leak into contracts.
    pub(crate) const SAMPLE: &str = r#"<?xml version="1.0"?>
<spanFile>
<fileFormat>4.00</fileFormat>
<created>202612071817</created>
<definitions><currencyDef><currency>INR</currency></currencyDef></definitions>
<pointInTime>
<date>20261207</date>
<isSetl>1</isSetl>
<clearingOrg>
<ec>NSCCL</ec>
<exchange><exch>NSE</exch>
<phyPf>
<pfId>1</pfId><pfCode>M&amp;M</pfCode><cvf>1.00</cvf>
<phy><cId>1</cId><pe>00000000</pe><p>3000.50</p><d>0</d><v>0</v>
<scanRate><r>1</r><priceScan>300</priceScan></scanRate>
<ra><r>1</r><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><a>0</a><d>1.0</d></ra>
</phy>
</phyPf>
<futPf>
<pfId>2</pfId><pfCode>M&amp;M</pfCode><cvf>1.00</cvf>
<undPf><exch>NSE</exch><pfId>1</pfId><pfCode>WRONG</pfCode><pfType>PHY</pfType></undPf>
<fut><cId>1</cId><pe>20261229</pe><p>3010.25</p><d>1.0</d><v>0.2</v>
<undC><exch>NSE</exch><pfId>1</pfId><cId>99</cId></undC>
<intrRate><val>0.07</val></intrRate>
<ra><r>1</r><a>1</a><a>2</a><a>3</a><a>4</a><a>5</a><a>6</a><a>7</a><a>8</a><a>9</a><a>10</a><a>11</a><a>12</a><a>13</a><a>14</a><a>15</a><a>16</a><d>0.98</d></ra>
</fut>
<fut><cId>2</cId><pe>20270125</pe><p>3030</p><cvf>2.5</cvf>
<ra><r>1</r><a>-1</a><a>-2</a><a>-3</a><a>-4</a><a>-5</a><a>-6</a><a>-7</a><a>-8</a><a>-9</a><a>-10</a><a>-11</a><a>-12</a><a>-13</a><a>-14</a><a>-15</a><a>-16</a><d>0.97</d></ra>
</fut>
</futPf>
<oopPf>
<pfId>3</pfId><pfCode>M&amp;M</pfCode><cvf>3.00</cvf>
<series><pe>20261229</pe><v>0.3</v><cvf>1.50</cvf>
<undC><cId>7</cId></undC>
<opt><cId>1</cId><o>C</o><k>3000.00</k><p>55.5</p><d>0.55</d><v>0.3</v>
<ra><r>1</r><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><a>1</a><d>0.5</d></ra>
</opt>
<opt><cId>2</cId><o>P</o><k>2950.50</k><p>20</p><d>-0.4</d><cvf>1.0</cvf>
<ra><r>1</r><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><a>2</a><d>-0.4</d></ra>
</opt>
</series>
<series><pe>20270125</pe>
<opt><cId>3</cId><o>C</o><k>3100</k><p>40</p>
<ra><r>1</r><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><a>3</a><d>0.3</d></ra>
</opt>
</series>
</oopPf>
</exchange>
<ccDef>
<cc>M&amp;M</cc><name>M&amp;M</name><currency>INR</currency><somMeth>GROSS</somMeth>
<pfLink><pfId>1</pfId><pfCode>M&amp;M</pfCode></pfLink>
<somTiers><tier><tn>0</tn><rate><r>1</r><val>0</val></rate></tier><tier><tn>1</tn><rate><r>1</r><val>4.5</val></rate></tier></somTiers>
<dSpread><spread>2</spread><chargeMeth>F</chargeMeth><rate><r>1</r><val>27.5</val></rate>
<pLeg><cc>M&amp;M</cc><pe>20261229</pe><rs>A</rs><i>1.000000</i></pLeg>
<pLeg><cc>M&amp;M</cc><pe>20270125</pe><rs>B</rs><i>1.000000</i></pLeg>
</dSpread>
<dSpread><spread>1</spread><chargeMeth></chargeMeth><rate><r>1</r><val>10</val></rate>
<pLeg><cc>M&amp;M</cc><pe>20261229</pe><rs>A</rs><i>2</i></pLeg>
<pLeg><cc>M&amp;M</cc><pe>20270125</pe><rs>B</rs></pLeg>
</dSpread>
</ccDef>
<interSpreads><dSpread><spread></spread><chargeMeth></chargeMeth><rate><r></r><val></val></rate></dSpread></interSpreads>
</clearingOrg>
</pointInTime>
</spanFile>
"#;

    #[test]
    fn parses_header_contracts_and_spreads() {
        let file = parse_xml(SAMPLE).unwrap();
        assert_eq!(file.file_format, "4.00");
        assert_eq!(file.created, "202612071817");
        assert_eq!(file.created_at().as_deref(), Some("2026-12-07 18:17"));
        assert_eq!(file.business_date, "20261207");
        assert!(file.is_settlement);
        assert_eq!(file.clearing_org, "NSCCL");
        assert_eq!(file.commodities.len(), 1);

        let mm = file.get("m&m").expect("entity decoded in the code");
        assert_eq!(mm.code, "M&M");
        assert_eq!(mm.underlying_price, 3000.50);
        assert_eq!(mm.som_rate, 4.5);
        assert_eq!(mm.physicals.len(), 1);

        assert_eq!(mm.futures.len(), 2);
        let fut = mm.find_future(20261229).unwrap();
        assert_eq!(fut.contract_id, 1, "undC's cId is ignored");
        assert_eq!(fut.pf_id, 2, "undPf's pfId is ignored");
        assert_eq!(fut.price, 3010.25);
        assert_eq!(fut.cvf, 1.0);
        assert_eq!(fut.risk[0], 1.0);
        assert_eq!(fut.risk[15], 16.0);
        assert_eq!(fut.composite_delta, 0.98);
        let far = mm.find_future(20270125).unwrap();
        assert_eq!(far.delta, 1.0, "futures delta defaults to 1");
        assert_eq!(far.cvf, 2.5);

        assert_eq!(mm.options.len(), 3);
        let call = mm.find_option(20261229, OptionKind::Call, 3000.0).unwrap();
        assert_eq!(call.price, 55.5);
        assert_eq!(call.cvf, 1.5, "series cvf beats the portfolio's");
        let put = mm.find_option(20261229, OptionKind::Put, 2950.5).unwrap();
        assert_eq!(put.cvf, 1.0, "contract cvf beats the series'");
        assert_eq!(put.composite_delta, -0.4);
        let far_call = mm.find_option(20270125, OptionKind::Call, 3100.0).unwrap();
        assert_eq!(far_call.cvf, 3.0, "portfolio cvf when the series has none");
        assert!(mm.find_option(20261229, OptionKind::Put, 3000.0).is_none());
        assert_eq!(mm.strikes(20261229, OptionKind::Call), vec![3000.0]);
        assert_eq!(mm.expiries(), vec![20261229, 20270125]);

        // Sorted by priority; the charge method without text reads as F; the
        // interSpreads template is not part of any commodity.
        assert_eq!(mm.spreads.len(), 2);
        assert_eq!(mm.spreads[0].priority, 1);
        assert_eq!(mm.spreads[0].charge_method, "F");
        assert_eq!(mm.spreads[0].rate, 10.0);
        assert_eq!(mm.spreads[0].legs[0].ratio, 2.0);
        assert_eq!(mm.spreads[0].legs[1].ratio, 1.0);
        assert_eq!(mm.spreads[1].rate, 27.5);
        assert_eq!(mm.spreads[1].legs[1].side, "B");
        assert_eq!(mm.spreads[1].legs[1].expiry, 20270125);
    }

    #[test]
    fn rejects_files_that_are_not_span() {
        for input in [
            &b"hello"[..],
            b"",
            b"<html><body>Not found</body></html>",
            b"<?xml version=\"1.0\"?><other/>",
        ] {
            let err = parse_span_bytes(input).unwrap_err().to_string();
            assert_eq!(err, NOT_SPAN, "{input:?}");
        }
    }

    #[test]
    fn reports_broken_or_incomplete_xml() {
        let broken = SAMPLE.replace("</fut>\n</futPf>", "</fit>\n</futPf>");
        let err = parse_xml(&broken).unwrap_err().to_string();
        assert!(err.starts_with("The SPAN file is damaged"), "{err}");

        let cut = &SAMPLE[..SAMPLE.find("<ccDef>").unwrap()];
        let err = parse_xml(cut).unwrap_err().to_string();
        assert!(err.contains("incomplete"), "{err}");

        let short = SAMPLE.replace("<a>16</a>", "");
        let err = parse_xml(&short).unwrap_err().to_string();
        assert!(err.contains("15 values"), "{err}");

        let bad = SAMPLE.replace("<a>16</a>", "<a>x</a>");
        let err = parse_xml(&bad).unwrap_err().to_string();
        assert!(err.contains("unreadable risk array value"), "{err}");

        let empty = "<spanFile><fileFormat>4.00</fileFormat></spanFile>";
        let err = parse_xml(empty).unwrap_err().to_string();
        assert!(err.contains("no futures or options"), "{err}");
    }

    #[test]
    fn whitespace_only_text_is_not_a_missing_value() {
        // ElementTree gives "" for whitespace and None for no text at all, so
        // marginism reads a blank charge method as unknown, an empty one as F.
        let blank = SAMPLE
            .replace("<chargeMeth></chargeMeth>", "<chargeMeth> </chargeMeth>")
            .replace(
                "<currency>INR</currency><somMeth>",
                "<currency>\n</currency><somMeth>",
            );
        let file = parse_xml(&blank).unwrap();
        let mm = file.get("M&M").unwrap();
        assert_eq!(mm.spreads[0].priority, 1);
        assert_eq!(mm.spreads[0].charge_method, "");
        assert_eq!(mm.spreads[1].charge_method, "F");
        assert_eq!(mm.currency, "");

        let missing = SAMPLE
            .replace("<chargeMeth></chargeMeth>", "<chargeMeth/>")
            .replace("<currency>INR</currency><somMeth>", "<somMeth>");
        let file = parse_xml(&missing).unwrap();
        let mm = file.get("M&M").unwrap();
        assert_eq!(mm.spreads[0].charge_method, "F");
        assert_eq!(mm.currency, "INR");
        assert_eq!(mm.som_method, "GROSS");
    }

    #[test]
    fn numbers_must_be_finite() {
        for bad in ["NaN", "inf", "-infinity", "1e999"] {
            let ra = SAMPLE.replace("<a>16</a>", &format!("<a>{bad}</a>"));
            let err = parse_xml(&ra).unwrap_err().to_string();
            assert!(err.contains("unreadable risk array value"), "{bad}: {err}");

            let price = SAMPLE.replace("<p>3010.25</p>", &format!("<p>{bad}</p>"));
            let err = parse_xml(&price).unwrap_err().to_string();
            assert!(err.contains("unreadable price"), "{bad}: {err}");

            // Optional values fall back to their defaults, as unreadable text does.
            let cvf = SAMPLE.replace("<cvf>2.5</cvf>", &format!("<cvf>{bad}</cvf>"));
            let file = parse_xml(&cvf).unwrap();
            let far = file.get("M&M").unwrap().find_future(20270125).unwrap();
            assert_eq!(far.cvf, 1.0, "{bad}");
        }
        let err = parse_xml(&SAMPLE.replace("<p>3010.25</p>", "<p>x</p>"))
            .unwrap_err()
            .to_string();
        assert_eq!(err, "The SPAN file has an unreadable price \"x\"");
        // An empty price is no price, as in marginism.
        let file = parse_xml(&SAMPLE.replace("<p>3010.25</p>", "<p></p>")).unwrap();
        assert_eq!(
            file.get("M&M")
                .unwrap()
                .find_future(20261229)
                .unwrap()
                .price,
            0.0
        );
    }

    #[test]
    fn refuses_text_that_cannot_be_a_span_value() {
        // Bytes that are not UTF-8 are refused, not decoded into a larger copy.
        let mut bytes = SAMPLE.as_bytes().to_vec();
        let at = SAMPLE.find("202612071817").unwrap();
        bytes.splice(at..at, [0xFF; 64]);
        let err = parse_xml_bytes(&bytes).unwrap_err().to_string();
        assert_eq!(
            err,
            format!("The SPAN file is damaged: byte {at} is not text")
        );
        assert_eq!(
            parse_xml_bytes(b"<\xFF\xFEnot xml")
                .unwrap_err()
                .to_string(),
            NOT_SPAN
        );

        // A value far longer than any SPAN value is refused before it is copied.
        let long = SAMPLE.replace("202612071817", &"1".repeat(MAX_VALUE_BYTES + 1));
        let err = parse_xml(&long).unwrap_err().to_string();
        assert!(err.contains("longer than 1024 characters"), "{err}");
        let fits = SAMPLE.replace("202612071817", &"1".repeat(MAX_VALUE_BYTES));
        assert_eq!(parse_xml(&fits).unwrap().created.len(), MAX_VALUE_BYTES);
        // Long text in elements that are not read costs nothing and is fine.
        let ignored = SAMPLE.replace(
            "<definitions>",
            &format!("<padding>{}</padding><definitions>", "x".repeat(100_000)),
        );
        assert!(parse_xml(&ignored).is_ok());
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
            for (name, content) in entries {
                zip.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(content).unwrap();
            }
            zip.finish().unwrap();
        }
        out
    }

    #[test]
    fn reads_the_first_spn_entry_of_a_zip() {
        let zip = zip_of(&[
            ("readme.txt", b"not this"),
            ("../../outside/NSCCL.20261207.S.SPN", SAMPLE.as_bytes()),
            ("second.spn", b"<spanFile/>"),
        ]);
        let file = parse_span_bytes(&zip).unwrap();
        assert_eq!(file.business_date, "20261207");
    }

    /// Marks the first entry of a zip as encrypted, in its local header and in
    /// the central directory, without encrypting anything.
    fn mark_first_encrypted(zip: &mut [u8]) {
        let find =
            |zip: &[u8], signature: &[u8]| zip.windows(4).position(|w| w == signature).unwrap();
        let local = find(zip, b"PK\x03\x04");
        zip[local + 6] |= 1;
        let central = find(zip, b"PK\x01\x02");
        zip[central + 8] |= 1;
    }

    #[test]
    fn entries_before_the_spn_are_never_opened() {
        let mut zip = zip_of(&[
            ("readme.txt", b"needs a password"),
            ("nsccl.20261207.s.spn", SAMPLE.as_bytes()),
        ]);
        mark_first_encrypted(&mut zip);
        let file = parse_span_bytes(&zip).unwrap();
        assert_eq!(file.business_date, "20261207");

        // The .spn itself has to be readable.
        let mut zip = zip_of(&[("nsccl.20261207.s.spn", SAMPLE.as_bytes())]);
        mark_first_encrypted(&mut zip);
        let err = format!("{:#}", parse_span_bytes(&zip).unwrap_err());
        assert!(err.starts_with("Could not read the zip archive"), "{err}");
    }

    #[test]
    fn zip_errors_are_clear() {
        let zip = zip_of(&[("readme.txt", b"no span here")]);
        assert_eq!(
            parse_span_bytes(&zip).unwrap_err().to_string(),
            "The zip holds no .spn file"
        );

        let zip = zip_of(&[("bad.spn", b"this is not xml")]);
        assert_eq!(parse_span_bytes(&zip).unwrap_err().to_string(), NOT_SPAN);

        assert_eq!(
            parse_span_bytes(b"PK\x03\x04 truncated")
                .unwrap_err()
                .to_string(),
            "The file is not a valid zip archive"
        );
    }

    #[test]
    fn reads_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nsccl.20261207.s.spn");
        std::fs::write(&path, SAMPLE).unwrap();
        assert_eq!(read_span_path(&path).unwrap().commodities.len(), 1);
        assert!(read_span_path(&dir.path().join("missing.spn")).is_err());
        assert!(read_span_path(dir.path()).is_err());
    }
}

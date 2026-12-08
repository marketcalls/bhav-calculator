# Bhav Downloader

A desktop app for Indian market data and margins, in three tabs:

- **Bhavcopy**: downloads the NSE equity bhavcopy for a day or a date range,
  keeps the files in a `data` folder, stores the stock prices in a SQLite
  database and shows NSE's trading holidays.
- **Brokerage calculator**: equity, F&O, currency and commodity charges,
  worked out the same way as Zerodha's brokerage calculator.
- **SPAN calculator**: upload NSE's daily SPAN file and build a portfolio of
  futures and options to see SPAN, exposure and total margin, with the same
  rules and numbers as Zerodha's SPAN calculator.

Built with Tauri 2 (Rust) and React with shadcn/ui.

## Run it

```
npm install
npm run tauri dev
```

Build an installer with `npm run tauri build`.

Requirements: Node.js, the Rust toolchain and the Tauri prerequisites for
your platform (WebView2 on Windows ships with Windows 10 and 11).

## Using the app

- **One day** is selected when the app opens, set to today (IST). On a
  weekend it opens on Friday. NSE publishes the day's file after the market
  closes; before that the app reports it as not published yet.
- **Date range** downloads every weekday from one date to another. Weekends
  are skipped without contacting NSE. Days with no file on NSE are recorded
  as holidays so the next run does not ask again.
- **Replace stored days** downloads days that are already in the database
  again and overwrites their prices. With it off, stored days are skipped and
  an archive already in the data folder is reused instead of downloading it
  again.
- The trading day calendar shows what is stored, which days were holidays
  and which failed. It fills in live while a download runs. NSE's listed
  holidays are marked with their names, future ones included, and the next
  market holiday has a ring around it.
- **Market holidays** lists NSE's trading holidays for a year and a segment
  (equities by default). The next weekday holiday is highlighted, and also
  named under the page title with the number of days to go. Holidays on a
  weekend are listed but never count as the next one.
- **Stored prices** shows the rows in the database for one day or for all
  days, filtered by symbol.
- The **Light** and **Dark** switch at the top right changes the theme. The
  app starts in light and remembers the last choice.

## Brokerage calculator

The **Brokerage calculator** tab works out Zerodha's brokerage, the statutory
charges and the net P&L of one buy and one sell, for:

- Equities - F&O: intraday equity, delivery equity, F&O futures and options
- Currency: futures and options (one lot is 1000 units), with the contract
  specifications
- Commodities: futures and options on MCX or NCO, with the commodity's lot
  multiplier, base value and trading unit

The formulas, rates and rounding are ported line for line from the
calculator published on zerodha.com (December 2026), so every figure matches
it exactly, including the places where it rounds to paise, rounds to rupees
or keeps a value as text. `src/features/brokerage/engine.test.ts` checks the
results against values read off the published calculator. When Zerodha or the
exchanges change their charges, update `engine.ts` and those tests together.

Two quirks of the published calculator are kept on purpose: when an options
field is cleared, Turnover and the notional turnover keep their last value
while everything else shows 0, and the number fields step by whole numbers
with the arrow keys. One is not: the published page forgets to update the
"Sample contract note" count after an F&O futures trade; here it always
counts every trade.

**+ Contract note** collects trades into a sample contract note, one for
equity and currency and one for commodities. Opening it shows each trade, the
charges added up and stamp duty worked out on the combined buy value, the way
the published calculator does.

## SPAN calculator

The **SPAN calculator** tab works out the SPAN and exposure margin of a
portfolio of NSE futures and options from NSE's own SPAN file, with the same
rules and the same numbers as Zerodha's F&O margin calculator
(https://zerodha.com/margin-calculator/SPAN/).

### The file to upload

NSE Clearing publishes a SPAN risk parameter file after every trading day on
NSE's derivatives reports page, https://www.nseindia.com/all-reports-derivatives
(the **NSE daily reports (derivatives)** link in the tab opens it). Download
the end of day settlement file, named like `nsccl.20261207.s.zip` (about
10 MB, holding a 50 MB `.spn` file), then click **Upload SPAN file** or drop
the file on the window. The zip and the extracted `.spn` both work, and
loading takes a second or two. **Replace file** loads another one; the rows
already in the table are priced again with it.

The margins are for the trade date: for a settlement file, the next trading
day after the file's business date (weekends and NSE's F&O holidays skipped),
for an intraday SPAN file its own business date. The tab shows both dates and
where each piece of reference data came from.

The form works like Zerodha's: pick Futures or Options, a contract (monthly
contracts such as `NIFTY 29-DEC-2026` and weekly option expiries such as
`NIFTY 08-DEC-2026`), the option type and strike for options, a quantity
(rounded up to whole lots; a negative quantity becomes a sell) and Buy or
Sell, then **Add**. Each row keeps the margin of its own contract from when it
was added; the combined box shows the whole portfolio, and the margin benefit
is the sum of the rows minus the combined total.

### What the app fetches by itself

Only the SPAN file has to be uploaded. The rest is fetched when a file loads:

| Data | Source | Fallback, with a warning in the tab |
| --- | --- | --- |
| Lot sizes | NSE's `fo_mktlots.csv`, downloaded again once the saved copy is a day old | the saved copy, else the list of 08-Dec-2026 built into the app |
| ELM rates | NSE's `ael_DDMMYYYY.csv` for the file's business date | 2% for indices, 3.5% for stocks, 5.25% for short stock options far out of the money |
| Closing prices | the EQ close of the business date in `nse.db`; when that day is not stored, its bhavcopy is downloaded first | the underlying price in the SPAN file |
| Trading holidays | NSE's list in `nse.db` (F&O, else equities), fetched when the year is missing | only weekends are skipped |

Both NSE files come from `nsearchives.nseindia.com`.

### Where the files are kept

`data/span` holds a copy of every uploaded SPAN file (under its own file
name, limited to letters, digits, dots, hyphens and underscores), the lot size
file and the ELM rate files. When the app starts it loads the newest stored
SPAN file by the business date in its name, so the calculator is ready without
a new upload. A copy is stored as uploaded: about 10 MB for NSE's `.zip`, but
about 54 MB for an extracted `.spn`, so uploading the zip saves space. Stored
SPAN files are never deleted, so remove old ones by hand. A copy is written
under a temporary `.part` name and renamed once complete, so a failed save (a
full disk, say) leaves no partial SPAN file behind.

### How the numbers match Zerodha

SPAN is worked out per underlying from the file's risk arrays, as in NSE's
SPAN algorithm (ported from the marginism library): the worst of the 16
scenarios, the calendar spread charge, the short option minimum and the net
option value. Zerodha's rules come on top: contracts that expire on the trade
date are priced apart from the rest, the scan risk is summed over the rows in the
order they were added and rounded half up to whole rupees as a floating point
number, exactly as Zerodha does it (750 x 162.45 sums to a hair under
121837.50, so both charge 121837, and the same rows in another order can
differ by one rupee), an underlying held only as bought options never needs
more than their value, the portfolio SPAN is floored at zero, and the premium
of short options is shown as premium receivable. Exposure margin uses NSE's
ELM rates: 2% for indices, the ael rate for stocks (including additional ELM),
the OTM rate for short stock options more than 30% out of the money, another
2% for short index options that expire on the trade date, and a third of the
rate on the farthest month's price for futures calendar spreads. The spread
benefit is always 0, as on Zerodha.

`src-tauri/tests/span_golden.rs` checks 55 answers captured from Zerodha's
calculator on 2026-12-08 for the file `nsccl.20261207.s`: the newest leg on its
own and the whole portfolio, for SPAN, exposure, premium receivable and total.
All match to within half a paisa. `src-tauri/tests/span_oracle.rs` checks 400
random portfolios against marginism.

One known difference: Zerodha prices the exposure margin of index options off
a reference price that is not in any of NSE's files (on 2026-12-08 it used
NIFTY 23997.35 and BANKNIFTY 55703.9, while the SPAN file says NIFTY 25921.2).
The app uses the SPAN file's underlying price, so the exposure margin of short
index options can differ from Zerodha's. The golden test feeds Zerodha's index
prices in for that reason; everything else, including all SPAN figures,
futures and stock options, matches the 55 captured answers.

## Data folder

```
data/
  nse.db                         SQLite database
  bhavcopy/zip/<year>/...        archives exactly as downloaded from NSE
  bhavcopy/csv/<year>/...        CSV files extracted from them
  span/                          uploaded SPAN files, NSE lot sizes and ELM rates
```

The folder is `data` at the project root during development (`tauri dev`)
and `%LOCALAPPDATA%\com.bhavdownloader.desktop\data` in an installed build.
Set the `BHAV_DATA_DIR` environment variable to use another location. The
**Open folder** button in the app opens it.

## What is stored

The bhavcopy lists every security traded in the cash market, including gold
bonds, government securities, REITs, InvITs and corporate bonds. Only rows
in the equity series are stored:

| Series | Meaning                                   |
| ------ | ----------------------------------------- |
| EQ     | Normal rolling settlement                 |
| BE     | Trade for trade                           |
| BZ     | Trade for trade, non-compliant companies  |
| SM     | SME platform                              |
| ST     | SME platform, trade for trade             |

Change the list in `STOCK_SERIES` in `src-tauri/src/parse.rs`. ETFs trade in
the EQ series and are included.

Table `stock_prices`, primary key `(trade_date, symbol, series)`:

| Column     | Type    | Notes                          |
| ---------- | ------- | ------------------------------ |
| trade_date | TEXT    | YYYY-MM-DD                     |
| symbol     | TEXT    |                                |
| series     | TEXT    |                                |
| isin       | TEXT    |                                |
| open       | REAL    |                                |
| high       | REAL    |                                |
| low        | REAL    |                                |
| close      | REAL    |                                |
| last       | REAL    | last traded price              |
| prev_close | REAL    |                                |
| volume     | INTEGER | shares traded                  |
| turnover   | REAL    | traded value in rupees         |
| trades     | INTEGER | number of trades               |

Two bookkeeping tables sit beside it: `bhavcopy_files` (which file each day
came from and how many rows it had) and `unavailable_days` (weekdays with no
bhavcopy on NSE).

`market_holidays` keeps NSE's trading holiday list, one row per segment and
date:

| Column          | Type | Notes                                        |
| --------------- | ---- | -------------------------------------------- |
| segment         | TEXT | NSE's code: CM (equities), FO, CD, COM, ...  |
| holiday_date    | TEXT | YYYY-MM-DD                                   |
| weekday         | TEXT | Monday to Sunday                             |
| description     | TEXT | NSE's name; a trailing `*` marks a day that still has a special session, such as Muhurat trading on Diwali |
| morning_session | TEXT | for segments that trade part of the day      |
| evening_session | TEXT |                                              |
| fetched_at      | TEXT | when the list was downloaded                 |

The app fetches the list from NSE's `holiday-master` API when no holidays are
stored for the current year or the stored copy is more than 7 days old, and
on **Update from NSE**. A refresh replaces only the years it contains, so
older years stay. Downloads use the equity list: a listed holiday is skipped
without contacting NSE, unless it has a special session, in which case its
bhavcopy is downloaded even on a weekend.

Example query:

```sql
SELECT trade_date, close, volume
FROM stock_prices
WHERE symbol = 'RELIANCE' AND series = 'EQ'
ORDER BY trade_date;
```

## NSE file formats

| Dates                 | File                                          |
| --------------------- | --------------------------------------------- |
| up to 5 July 2024     | `cmDDMONYYYYbhav.csv.zip` (original layout)   |
| from 2024 onwards     | `BhavCopy_NSE_CM_0_0_0_YYYYMMDD_F_0000.csv.zip` (UDiFF) |

Both come from `nsearchives.nseindia.com`. The app picks the right one for
each date, and falls back to the other if the first is missing. Requests are
spaced 400 ms apart.

## Tests

```
npm test                   # brokerage and SPAN calculator rules
cd src-tauri
cargo test                 # parser, database, URL and SPAN tests, offline
cargo test -- --ignored    # downloads real files and the holiday list from NSE
```

The SPAN tests that need the sample file (`span_golden.rs`, `span_oracle.rs`
and the upload test in `src/span/commands.rs`) read
`samples/nsccl.20261207.s.zip` at the project root, which is not in git:
download it from
https://nsearchives.nseindia.com/archives/nsccl/span/nsccl.20261207.s.zip
into that folder, or set `SPAN_SAMPLE` to point elsewhere. Without the file
they print a note and pass. The parse
time of the release build is shown by
`cargo test --release --test span_golden -- --ignored --nocapture parse_timing`.

## Project layout

```
src/                        React frontend
  components/               download panel, calendar, holiday list, activity list, price table
  features/brokerage/       brokerage calculator: engine, commodity data, contract note, screens
  features/span/            SPAN calculator: file strip, entry form, combined margin, table
  hooks/use-downloader.ts   runs downloads and listens for progress events
  hooks/use-holidays.ts     loads the holiday list and refreshes it from NSE
  hooks/use-span.ts         SPAN file loading, file drops and the portfolio
  lib/api.ts                typed wrappers around the Tauri commands
  lib/span.ts               SPAN command types and Zerodha's form and number rules
  lib/span-api.ts           SPAN commands and the file dialog
  lib/span-portfolio.ts     table rows and combined margin, one request at a time
  lib/theme.tsx             light and dark theme, saved between launches
src-tauri/src/
  commands.rs               Tauri commands and progress events
  pipeline.rs               one trading day: download, extract, parse, store
  source.rs                 NSE URLs and file names
  fetch.rs                  HTTP client with retries, for zip files and JSON
  holidays.rs               NSE holiday list parsing
  parse.rs                  CSV parsing for both layouts, series filter
  db.rs                     SQLite schema and queries
  paths.rs                  data folder layout
  span/                     SPAN calculator
    parser.rs               streaming SPAN XML parser, zip handling
    model.rs                commodities, futures, options, spreads
    engine.rs               SPAN risk per underlying and the portfolio margin
    exposure.rs             ELM rates and exposure margin
    catalog.rs              contract list and lot sizes, as Zerodha lists them
    book.rs                 a loaded file with its reference data, legs and results
    refdata.rs              lot sizes, ELM rates, prices and trade date, cached in data/span
    commands.rs             Tauri commands of the tab
```

## Credits

The SPAN engine in `src-tauri/src/span` is a Rust port of the
[marginism](https://github.com/marketcalls/marginism) Python library, which is
MIT licensed. Its licence notice is in `THIRD_PARTY_NOTICES.md`.

Zerodha's calculators were used only as a reference to check the numbers
against; this project is not affiliated with Zerodha or NSE.

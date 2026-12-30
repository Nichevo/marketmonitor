//! MarketMonitor's engine. The desktop window calls into this; nothing here knows about windows.
//!
//! - [`paths`]: where the data folder is.
//! - [`defaults`]: the market and macro symbols every install watches.
//! - [`charts`]: chart data for a range, with indicators (pure, tested).
//! - [`ahead`]: forecast lines for a chart, and how each did on the past.
//! - [`athome`]: charts and trend reads in NZ dollars.
//! - [`scan`]: the trend scanner and movers (pure, tested).
//! - [`calendar`]: the economic and company calendar and chart event markers.
//! - [`alerts`]: which moves are worth a notification (pure, tested).
//! - [`dock`], [`dockprices`], [`dockviews`]: the file Window Dock reads, and the prices and views in it.
//! - [`markets`]: what makes up an index, by company and sector, and private companies.
//! - [`deep`]: ten years of a company's accounts and its annual reports.
//! - [`backups`]: a small daily copy of what can't be downloaded again.
//! - [`handouts`]: prices for other programs on this PC that ask for them.
//! - [`crowd`]: what other people are doing and fearing, each measure beside its own past.
//! - [`positions`]: who holds the bets in US futures.
//! - [`reader`]: a page of market moves for a newsletter reader on this PC.
//! - [`rebalance`]: the days index and balanced funds have to trade.
//! - [`mentioned`]: price history for every share any screen names.
//! - [`shorts`]: how much of each Australian share and US share is sold short.
//! - [`tape`]: what the ticker shows and in which order.
//! - [`upkeep`]: which sources work, the background jobs, and the log.
//! - [`sync`]: fetches quotes and history and saves them (network).

pub mod after;
pub mod ahead;
pub mod alerts;
pub mod announcements;
pub mod around;
pub mod athome;
pub mod dock;
pub mod dockprices;
pub mod dockviews;
pub mod backups;
pub mod calendar;
pub mod charts;
pub mod company;
pub mod congress;
pub mod crowd;
pub mod deep;
pub mod defaults;
pub mod dig;
pub mod econ_banks;
pub mod econ_brief;
pub mod econ_figures;
pub mod economy;
pub mod finder;
pub mod handouts;
pub mod health;
pub mod highlights;
pub mod holdings;
pub mod markets;
pub mod mentioned;
pub mod models;
pub mod paths;
pub mod positions;
pub mod newreports;
pub mod reader;
pub mod rebalance;
pub mod related;
pub mod reports;
pub mod returns;
pub mod rules;
pub mod scan;
pub mod shorts;
pub mod sync;
pub mod tape;
pub mod updates;
pub mod upkeep;
pub mod watchinfo;
pub mod world;
pub mod yeardays;

pub use sync::{Need, Service};

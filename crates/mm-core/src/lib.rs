//! MarketMonitor's calculations. Everything here is a pure function of its inputs, so the
//! same numbers come out every time and every function has tests.

pub mod accounts;
pub mod newyear;
pub mod after;
pub mod ahead;
pub mod announce;
pub mod athome;
pub mod backups;
pub mod banks;
pub mod bars;
pub mod breadth;
pub mod brief;
pub mod calendar;
pub mod closes;
pub mod congress;
pub mod crowd;
pub mod econ;
pub mod forecast;
pub mod fundamentals;
pub mod highlights;
pub mod holdings;
pub mod hours;
pub mod indicators;
pub mod longview;
pub mod market;
pub mod models;
pub mod moves;
pub mod options;
pub mod positions;
pub mod reader;
pub mod rebalance;
pub mod releases;
pub mod report;
pub mod screen;
pub mod shorts;
pub mod symbols;
pub mod stopped;
pub mod tape;
pub mod trades;
pub mod trend;
pub mod updates;
pub mod upkeep;
pub mod yeardays;

pub use bars::Bar;

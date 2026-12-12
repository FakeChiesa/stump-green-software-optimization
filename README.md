# Green Software Optimization of Stump

> **Research Fork of [`stumpapp/stump`](https://github.com/stumpapp/stump)** — Empirical energy-efficiency analysis and architectural optimizations for self-hosted digital media servers.

[![Upstream](https://img.shields.io/badge/Upstream-stumpapp%2Fstump-blue)](https://github.com/stumpapp/stump)
[![License: MIT](https://img.shields.io/badge/License-MIT-CF9977.svg)](./LICENSE)
[![Report](https://img.shields.io/badge/Report-PDF-red)](./Green_Software_Report.pdf)

<!-- Uncomment and add your DOI once published on Zenodo:
[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.XXXXXXX.svg)](https://doi.org/10.5281/zenodo.XXXXXXX)
-->

## Overview

This repository contains the source code, optimizations, and technical report (**[`Green_Software_Report.pdf`](./Green_Software_Report.pdf)**) from a university Green Software Engineering research project evaluating and reducing the energy consumption of **[Stump](https://stumpapp.dev/)**—an open-source comics, manga, and digital book server built with Rust, Axum, SeaORM, and React.

Library scanning, thumbnail generation, and database ingestion are among the most I/O- and CPU-intensive workloads in self-hosted media servers. By profiling Stump's ingestion pipeline under controlled library benchmarks, we identified key energy bottlenecks and implemented targeted backend optimizations.

---

## Key Optimizations & Experimental Results

| Optimization Area                  | Architectural Change                                                                                                                                   | Measured Impact                                       |
| :--------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------- | :---------------------------------------------------- |
| **Batched SQLite Media Insertion** | Replaced per-item database inserts during library scans with batched transactional insertions to minimize disk fsyncs and SQLite transaction overhead. | **~92.4% reduction** in insertion energy/overhead     |
| **In-Memory Thumbnail Metadata**   | Eliminated redundant filesystem and metadata round-trips by retaining thumbnail metadata in memory during processing.                                  | **~9.4% reduction** in thumbnail processing overhead  |
| **Thumbnail Concurrency Tuning**   | Tuned worker concurrency levels (**10 vs. 8** workers) to balance CPU utilization, context switching, and thermal/power draw.                          | Improved throughput-per-joule during batch generation |

Full experimental methodology, power measurement setup, statistical analysis, and discussion are documented in **[`Green_Software_Report.pdf`](./Green_Software_Report.pdf)**.

---

## Repository Structure

```text
├── apps/
│   ├── server/          # Axum HTTP server & library scanning/ingestion endpoints
│   ├── web/             # React web client
│   ├── desktop/         # Tauri desktop client
│   └── expo/            # React Native mobile client
├── core/                # Core Rust library (media scanner, thumbnail pipeline, job runner)
├── crates/              # Supporting Rust crates (cli, codegen, graphql, integrations)
├── database/            # SeaORM migrations and models
├── packages/            # Shared TypeScript packages (sdk, client, components, browser)
├── docs/                # Documentation site
└── Green_Software_Report.pdf  # Full research paper & energy benchmark results
```

# cache_key_auditor

Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)

A small, free, open source command-line tool, part of the AIU (Artificial Intelligence University) primitives.

## The problem

A pipeline is a chain of steps that prepares data and trains a model. Caching means reusing the stored result of a step. The cache key is a short code computed from what the step declares it depends on. If the step also reads something else, such as today's date, the key stays the same while the right answer changes, and the pipeline reports success with an old result.

`cache_key_auditor` reads the pipeline definition and the Python code of its steps, without running them, and reports what each cached step appears to read that its cache key does not cover. It also lists what it cannot see. It never says that a cache is safe.

## Quick start

```
cargo install --path .
cd conformance/cases/demonstration
cache_key_auditor scan --pipeline dvc.yaml --source src --output_format text
```

The recorded example reports a date read in one stage, an undeclared helper file and an unseeded shuffle in another, a clean control stage, and a shell script stage that could not be scanned.

## What it reads

| Definition | Cached steps taken from |
|---|---|
| Data Version Control `dvc.yaml` | stages |
| Compiled Kubeflow Pipelines YAML | tasks, with embedded lightweight component code |
| Argo Workflows YAML | script and container templates with `memoize`, inline ones included |
| Python file with `component` decorators | component functions |

## What it reports

Reads of the clock, environment variables, external addresses, undeclared paths, floating image tags and model revisions, unseeded random numbers, unpinned packages, local source files outside the declared inputs, and inputs and run values left out of a hand written Argo key.

## Commands

| Command | Purpose |
|---|---|
| `scan` | audit a pipeline; `--output_format json`, `text` or `sarif` |
| `list_rules` | print the hazard rules (editable data, replace with `--rules`) |
| `list_blind_spots` | print what the tool can never see |
| `validate_document` | check a JSON document against a published schema in `schemas/` |

Templates referred to but not defined in the file are listed as unscanned. The text report states how many steps are cached.

A seed set before a function is called covers the draws inside it, within one file. A seed read from a declared entry of a parameter file counts as declared.

`scan` also accepts `--configuration`, `--waiver_file`, `--current_date`, `--out`, `--fail_on_cannot_see` and `--log_level`.

Exit codes: `0` no hazard found, `1` finding, `2` configuration or schema error, `3` unreadable input, `4` internal error.

## Cloud storage

The default build reads local files only. Build with `--features cloud_storage` to use `gs://`, `s3://` and `abfss://` locations with each platform's standard credential variables.

| Platform | Tested how |
|---|---|
| Local, Linux | tested |
| Amazon S3 form | moto emulator only |
| Azure form | Azurite emulator only |
| Google form | read and list on fake-gcs-server; write on an in-memory store only |
| Real clouds | not tested |

## Tests

`cargo test` runs 35 tests. With the local emulators running, `EMULATOR_TESTS=1 cargo test --all-features` runs 39.

## Limits

Only Python step code is read. Static reading is never complete, and the false alarm rate on real pipelines has not been measured. See [docs/6_Completion_v4.txt](docs/6_Completion_v4.txt).

## Documents

- [Planning documents](docs)
- [Paper](paper/cache_key_auditor_paper_v3.txt)
- [Constitution of the primitives](CONSTITUTION.md)

License: Apache-2.0

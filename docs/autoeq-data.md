# Offline AutoEq metadata and target templates

This release derives its public dataset from [AutoEq at 7ae0f56](https://github.com/jaakkopasanen/AutoEq/tree/7ae0f56d53074872b028649617a22bbb4232feb7). The upstream project is distributed with an [MIT license](../rust/desktop/licenses/AutoEq-MIT.txt), © 2018–2022 Jaakko Pasanen. The original source and measurement contributor names are retained in each selection. Neither the FiiO website UI bundle, local preset exports, headphone measurement curves nor measured response traces are in this distribution.

Run `python rust/desktop/tools/generate_autoeq_metadata.py` from the repository. The generator verifies the pinned Git blobs from the fixed tree. For each source it parses only the published result index headings, names and fixture-routing data from the name indexes. Ten records with unknown fixture IDs in the live service are not offered. One documented alternate fixture field is aligned with the service's public label; another normalizes one ambiguous whitespace variant. The resulting 6,033 names and all 8,840 ordered choices were independently compared against the service directory after filtering null fixtures. No collection of endpoint JSON is shipped.

The 11 target templates are sampled in log frequency from upstream `webapp/data/targets.json`, 142 points at 20 × 1.05^i Hz, normalized at the point nearest 1 kHz. These lightweight previews are not imported measurements or the calculated PEQ response. Compared to the local service-produced templates, ten differ by <0.001 dB at all sampled points; the largest difference on the remaining JM-1 template is 0.026 dB.

Generated output SHA-256:

- entries.json: `a136e16ca3a2ba4925ba8d88b9bf4b67e8e318d24b635fa69a93f6c79ca42fd3`
- targets.json: `c9de5d4136d12a593f4b12c07ddf4c562e3b5c962da2572054dfa585f96dc927`
- target_curves.json: `da341b4d3a32551006b4ba7f776454c910c31e37503b67b15040cc7f0307d529`

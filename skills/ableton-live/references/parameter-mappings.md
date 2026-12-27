# Raw parameter values

Envelopes (`set_clip_envelope`) always take raw values, and some third-party
plugins ignore or misread `display` strings. These mappings were measured in
Live 12.4.

## Live mixer and stock devices

| Control | Raw value |
|---|---|
| Track volume | 0.85 = 0 dB, 0.625 = −9, 0.5 = −14, 0.238 = −30 |
| Send | 1.0 = 0 dB, 0.75 = −10, 0.70 = −12, 0.5 = −20, 0 = −inf |
| Pan | 0.5 = centre (0–1) |
| Mixer envelope indices (`device_index: -1`) | 0 volume, 1 pan, 2 track on, 3+ sends A, B, C… |
| Utility Output | dB / 35 (range −1 to 1), e.g. −2 dB = −0.057 |
| Drift Volume (param 64) | 0.5 = −6 dB |
| Drift LP Freq | ln(f / 20) / ln(1000) |

## Measuring a new mapping

The display returned by `set_device_parameters` can lag one call behind, so read it
back with a separate `get_device_parameters` call. Sample a control at
0, 0.1 … 1.0 and fit the curve:

```python
for v in (0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0):
    set_device_parameters(track_index=t, device_index=d, values=[{"name": name, "value": v}])
    shown = get_device_parameters(track_index=t, device_index=d)  # then read name's display_value
```

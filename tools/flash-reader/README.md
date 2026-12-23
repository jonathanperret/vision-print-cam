# The flash reader that camdump.py uploads

`flstub.py` and `stub_build.py` are unmodified copies from
[tbelbek/luxorparts-kdc030d-re](https://github.com/tbelbek/luxorparts-kdc030d-re) (`tools/`, commit `c3850025e9d35122e485c467772e3d529150aca6`),
under the MIT licence in [LICENSE](LICENSE). That repository was a submodule here until 2026-12-23.

`flstub.py` can also build a payload that erases and programs. [camdump.py](../camdump.py) builds it with an empty write window,
so that every such request is rejected.

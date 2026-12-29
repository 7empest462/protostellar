HYREC-2 is vendored from https://github.com/nanoomlee/HYREC-2 at commit
`fe23a4d18efac7dd18fd4b16d07256f0c986a2a4`.

The simulator builds HYREC-2's SWIFT model from the C sources here. Its runtime
tables (`Alpha_inf.dat`, `R_inf.dat`, `fit_swift.dat`, and
`two_photon_tables.dat`) are in `assets/cosmology/hyrec2/`.

HYREC-2 includes primordial hydrogen and helium recombination and radiative
transfer. It does not model astrophysical reionization; the simulator adds a
separate tanh reionization history for that later epoch.

The simulator supplies its existing radiation-only neutrino background as
massless radiation, consistent with `CosmologyConfig`; it does not add a
separate massive-neutrino model.

Please retain the upstream `LICENSE` when redistributing this source. For the
scientific method and citations, see the references in the upstream `README.md`.

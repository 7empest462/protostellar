# Standard BBN yield table

`alterbbn22_sbbn_grid.csv` contains standard-network Big Bang nucleosynthesis yields
generated with AlterBBN 2.2 (AlterBBNstiff source revision
`4ca3d19b571f26235b30f0fb88ceef0e74dbdc8e`). Only the numerical outputs are included;
the generator source is not part of this project.

The grid has 121 logarithmically spaced baryon-to-photon ratios,
`eta10 = 273.9 * Omega_b h^2`, spanning 0.5 through 45. At each point the standard
network was initialized with its default standard-cosmology settings (three effective
neutrino species, zero neutrino chemical potentials, no extra dark-radiation or stiff
component), and the network's `nucl_err` covariance calculation supplied the tabulated
uncertainties. These are propagated network-rate uncertainties, not total observational
or cosmological-parameter uncertainties.

The CSV columns are `eta10`, `Yp`, `sigma_Yp`, `D_over_H`, `sigma_D_over_H`,
`Li7_over_H`, and `sigma_Li7_over_H`. Lithium-7 includes the post-decay contribution
from beryllium-7. The runtime interpolates `Yp` linearly and positive ratios and their
uncertainties logarithmically. It rejects baryon densities outside the table rather than
extrapolating.

#include <math.h>
#include <stdio.h>
#include <string.h>

#include "history.h"

static void copy_error(char *destination, size_t capacity, const char *message) {
  if (destination == NULL || capacity == 0) {
    return;
  }
  snprintf(destination, capacity, "%s", message == NULL ? "HYREC-2 failed" : message);
}

static int verify_data_files(const char *data_directory, char *error_output,
                             size_t error_capacity) {
  const char *files[] = {
      ALPHA_FILE,
      RR_FILE,
      FIT_FILE,
      TWOG_FILE,
  };
  char path[SIZE_InputFile];
  for (size_t index = 0; index < sizeof(files) / sizeof(files[0]); ++index) {
    const int written =
        snprintf(path, sizeof(path), "%s%s", data_directory, files[index]);
    if (written < 0 || (size_t)written >= sizeof(path)) {
      copy_error(error_output, error_capacity, "HYREC-2 data path is too long");
      return 0;
    }
    FILE *file = fopen(path, "r");
    if (file == NULL) {
      copy_error(error_output, error_capacity, path);
      return 0;
    }
    fclose(file);
  }
  return 1;
}

int protostellar_hyrec_compute_history(
    double h, double t0, double omega_b, double omega_m, double omega_lambda,
    double omega_k, double omega_r, double y_he, const char *data_directory,
    size_t sample_count, double *xe_output, char *error_output,
    size_t error_capacity) {
  if (data_directory == NULL || sample_count < 2 || xe_output == NULL ||
      h <= 0.0 || omega_b <= 0.0 || omega_m < omega_b || y_he < 0.0 ||
      y_he >= 1.0) {
    copy_error(error_output, error_capacity, "invalid HYREC-2 input parameters");
    return 1;
  }
  if (!verify_data_files(data_directory, error_output, error_capacity)) {
    return 2;
  }

  HYREC_DATA data = {0};
  data.path_to_hyrec = (char *)data_directory;
  hyrec_allocate(&data, 8000.0, 0.0);
  if (data.error != 0) {
    copy_error(error_output, error_capacity, data.error_message);
    hyrec_free(&data);
    return 3;
  }

  REC_COSMOPARAMS *cosmo = data.cosmo;
  INJ_PARAMS *injection = cosmo->inj_params;
  memset(cosmo, 0, sizeof(*cosmo));
  cosmo->inj_params = injection;
  memset(cosmo->inj_params, 0, sizeof(*cosmo->inj_params));
  cosmo->h = h;
  cosmo->T0 = t0;
  cosmo->obh2 = omega_b * h * h;
  cosmo->ocbh2 = omega_m * h * h;
  cosmo->odeh2 = omega_lambda * h * h;
  cosmo->okh2 = omega_k * h * h;
  cosmo->orh2 = omega_r * h * h;
  cosmo->onuh2 = 0.0;
  cosmo->w0 = -1.0;
  cosmo->wa = 0.0;
  cosmo->Neff = 3.046;
  cosmo->Nur = 3.046;
  cosmo->Nmnu = 0.0;
  cosmo->YHe = y_he;
  cosmo->fHe = y_he / ((1.0 - y_he) * 3.97153);
  cosmo->nH0 = 11.223846333047e-6 * cosmo->obh2 * (1.0 - y_he);
  cosmo->fsR = 1.0;
  cosmo->meR = 1.0;
  cosmo->dlna = DLNA_SWIFT;
  cosmo->nz = (double)data.Nz;
  cosmo->inj_params->odmh2 = cosmo->ocbh2 - cosmo->obh2;

  hyrec_compute(&data, MODEL);
  if (data.error != 0) {
    copy_error(error_output, error_capacity, data.error_message);
    hyrec_free(&data);
    return 4;
  }

  const double z_max = data.zmax;
  for (size_t index = 0; index < sample_count; ++index) {
    const double z = z_max * (double)index / (double)(sample_count - 1);
    xe_output[index] = hyrec_xe(z, &data);
  }

  hyrec_free(&data);
  return 0;
}

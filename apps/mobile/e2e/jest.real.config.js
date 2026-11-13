/** Jest config for the shipping-build smoke tests: no seam, no overlay, only what a user can do. */
module.exports = {
  ...require('./jest.config.js'),
  testMatch: ['<rootDir>/e2e/real/**/*.e2e.ts'],
};

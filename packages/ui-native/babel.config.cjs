// Babel for the Jest run only (the package itself is compiled by tsc): the React Native preset handles TypeScript and JSX.
module.exports = { presets: ['module:@react-native/babel-preset'], plugins: ['@babel/plugin-transform-export-namespace-from'] };

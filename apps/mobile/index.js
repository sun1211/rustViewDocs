// Entry of the UI runtime (an allowed default-export entry, convention §7): registers the root component.
import "react-native-gesture-handler";
import { AppRegistry } from "react-native";
import { App } from "./src/App";
import { name as appName } from "./app.json";

AppRegistry.registerComponent(appName, () => App);

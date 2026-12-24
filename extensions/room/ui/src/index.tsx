// The entry of the bundle: the core renders the components exported under the
// names the executable declares (src/lib.rs).
import css from "../index.css?inline";
import { installStyles } from "./styles";

installStyles("pdo-ext-room-styles", css);

export { default as CallBar } from "./call/CallBar";
export { default as RoomPage } from "./RoomPage";

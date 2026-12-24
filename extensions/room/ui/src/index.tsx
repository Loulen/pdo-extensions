// The entry of the bundle: the core renders the component exported under the
// name the executable declares (src/lib.rs).
import css from "../index.css?inline";
import { installStyles } from "./styles";

installStyles("pdo-ext-room-styles", css);

export { default as RoomPage } from "./RoomPage";

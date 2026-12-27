import "chessground/assets/chessground.base.css";
import "chessground/assets/chessground.brown.css";
import "chessground/assets/chessground.cburnett.css";
import "./styles.css";
import { api } from "./api";
import { showMenu } from "./screens/menu";
import { applyTheme } from "./theme";

// Set the theme first, so the menu doesn't flash in the wrong colors.
api
  .settings()
  .then(({ theme }) => applyTheme(theme))
  .catch(console.error)
  .finally(showMenu);

import { Image, type ImageAsset, type ImageStyle, type StyleProp } from "nsh";
import add from "./icons/add.svg";
import archive from "./icons/archive.svg";
import arrowBack from "./icons/arrow_back.svg";
import autoFixHigh from "./icons/auto_fix_high.svg";
import calendarMonth from "./icons/calendar_month.svg";
import close from "./icons/close.svg";
import cropSquare from "./icons/crop_square.svg";
import favorite from "./icons/favorite.svg";
import favoriteBorder from "./icons/favorite_border.svg";
import history from "./icons/history.svg";
import moreHoriz from "./icons/more_horiz.svg";
import playArrow from "./icons/play_arrow.svg";
import refresh from "./icons/refresh.svg";
import remove from "./icons/remove.svg";
import settings from "./icons/settings.svg";
import sportsEsports from "./icons/sports_esports.svg";
import timer from "./icons/timer.svg";

/** Material Symbols (Rounded), weight 400, bundled as SVG assets and tinted by the theme. */
export const icons = {
  add,
  archive,
  arrowBack,
  autoFixHigh,
  calendarMonth,
  close,
  cropSquare,
  favorite,
  favoriteBorder,
  history,
  moreHoriz,
  playArrow,
  refresh,
  remove,
  settings,
  sportsEsports,
  timer,
};

/** A Material Symbol, 20px unless `class` resizes it; tint it with `tint-<token>` or `style.tintColor`. */
export function Icon(props: {
  src: ImageAsset;
  class?: string;
  style?: StyleProp<ImageStyle>;
  label?: string;
}) {
  return (
    <Image
      src={props.src}
      accessibilityLabel={props.label}
      accessibilityElementsHidden={props.label === undefined}
      class={"h-5 w-5 shrink-0 " + (props.class ?? "")}
      style={props.style}
    />
  );
}

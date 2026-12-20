import { effect } from "nsh";
import { Dialog, type DialogProps } from "nsh/base";
import { dialogClosed, dialogOpened } from "./activity";
import { dialogRecipe } from "./library-styles";

/** `nsh/base`'s Dialog, counted while mounted so the updater waits for open dialogs. */
export function AppDialog(props: DialogProps) {
  effect(() => {
    dialogOpened();
    return () => dialogClosed();
  });
  const recipe = () => dialogRecipe();
  return (
    <Dialog
      {...props}
      class={props.class !== undefined ? `${recipe().class} ${props.class}` : recipe().class}
      style={props.style !== undefined ? [recipe().style, props.style] : recipe().style}
      backdropClass={props.backdropClass ?? recipe().backdropClass}
    />
  );
}

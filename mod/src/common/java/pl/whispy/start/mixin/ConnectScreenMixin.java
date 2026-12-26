package pl.whispy.start.mixin;

import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.TitleScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import pl.whispy.start.Gate;
import pl.whispy.start.Screens;

/** Na serwer można wejść też z pominięciem menu, na przykład z argumentów gry. */
@Mixin(ConnectScreen.class)
abstract class ConnectScreenMixin {
    @Inject(method = "startConnecting", at = @At("HEAD"), cancellable = true)
    private static void whispy$lock(CallbackInfo info) {
        if (!Gate.closed()) return;
        Screens.open(new TitleScreen());
        info.cancel();
    }
}

package pl.whispy.start.mixin;

import net.minecraft.client.main.Main;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Main.class)
abstract class MainMixin {
    /**
     * Gdy nie da się otworzyć okna, gra tylko wraca z {@code main}. Wątek In-Game Account Switchera
     * trzymałby wtedy Javę w tle bez końca, a launcher myślałby, że gra działa.
     */
    @Inject(
            method = "main",
            remap = false,
            at = @At(
                    value = "INVOKE",
                    remap = false,
                    shift = At.Shift.AFTER,
                    target = "Lorg/slf4j/Logger;warn(Ljava/lang/String;Ljava/lang/Throwable;)V"))
    private static void whispy$exit(CallbackInfo info) {
        System.exit(1);
    }
}

package pl.whispy.start.mixin;

import com.llamalad7.mixinextras.sugar.Local;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.server.WorldStem;
import net.minecraft.world.level.storage.LevelStorageSource;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import pl.whispy.start.Gate;
import pl.whispy.start.Screens;
import pl.whispy.start.WhispyStart;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
    @Inject(method = "onGameLoadFinished", at = @At("TAIL"))
    private void whispy$ready(CallbackInfo info) {
        WhispyStart.ready();
    }

    /** Każdy świat, także otwierany z argumentów gry, przechodzi przez tę metodę. */
    @Inject(method = "doWorldLoad", at = @At("HEAD"), cancellable = true)
    private void whispy$lock(
            CallbackInfo info,
            @Local(argsOnly = true) LevelStorageSource.LevelStorageAccess world,
            @Local(argsOnly = true) WorldStem data) {
        if (!Gate.closed()) return;
        data.close();
        world.safeClose();
        Screens.open(new TitleScreen());
        info.cancel();
    }
}

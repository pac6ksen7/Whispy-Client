package pl.whispy.start.mixin;

import java.util.Set;

import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.contents.TranslatableContents;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import pl.whispy.start.Gate;

@Mixin(TitleScreen.class)
abstract class TitleScreenMixin extends Screen {
    @Unique
    private static final Set<String> WHISPY_LOCKED =
            Set.of("menu.singleplayer", "menu.multiplayer", "menu.online", "menu.playdemo", "menu.resetdemo");

    private TitleScreenMixin(Component title) {
        super(title);
    }

    @Inject(method = "init", at = @At("TAIL"))
    private void whispy$lock(CallbackInfo info) {
        Gate.onTitleScreen();
        AbstractWidget first = null;
        for (GuiEventListener child : children()) {
            if (child instanceof AbstractWidget widget
                    && widget.getMessage().getContents() instanceof TranslatableContents text
                    && WHISPY_LOCKED.contains(text.getKey())) {
                if (first == null) first = widget;
                // Tylko wyłączamy. Włączenie mogłoby zdjąć blokadę nałożoną przez samą grę.
                if (Gate.closed()) widget.active = false;
            }
        }
        if (first != null && Gate.needsButton()) {
            addRenderableWidget(Gate.button(this, first.getX(), first.getY() - 24, first.getWidth()));
        }
    }
}

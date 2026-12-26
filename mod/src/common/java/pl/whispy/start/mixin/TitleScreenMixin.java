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
    /** Tu kończy się logo gry. */
    @Unique
    private static final int WHISPY_TOP = 84;

    /** Pierwszy przycisk menu, nad którym ma stanąć logowanie. */
    @Unique
    private AbstractWidget whispy$first;

    @Unique
    private AbstractWidget whispy$login;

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
        whispy$first = null;
        if (first != null && Gate.needsButton()) {
            whispy$first = first;
            whispy$login = addRenderableWidget(Gate.button(this, first.getX(), first.getY() - 24, first.getWidth()));
        }
    }

    /** Mod Menu przesuwa przyciski dopiero po {@code init}, więc miejsce jest znane chwilę później. */
    @Inject(method = "tick", at = @At("HEAD"))
    private void whispy$place(CallbackInfo info) {
        if (whispy$first == null) return;
        int top = whispy$first.getY();
        int down = Math.max(0, WHISPY_TOP + 24 - top);
        int end = whispy$y("menu.options");
        for (GuiEventListener child : children()) {
            if (child instanceof AbstractWidget widget
                    && widget != whispy$login
                    && widget.getY() >= top
                    && widget.getY() < end) {
                widget.setY(Math.min(widget.getY() + down, end - 24));
            }
        }
        whispy$login.setY(whispy$first.getY() - 24);
        whispy$first = null;
    }

    @Unique
    private int whispy$y(String key) {
        for (GuiEventListener child : children()) {
            if (child instanceof AbstractWidget widget
                    && widget.getMessage().getContents() instanceof TranslatableContents text
                    && text.getKey().equals(key)) {
                return widget.getY();
            }
        }
        return height;
    }
}

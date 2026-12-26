package pl.whispy.start.mixin;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Pseudo;
import pl.whispy.start.AccountKey;
import ru.vidtu.ias.crypt.HardwareCrypt;

/** In-Game Account Switcher może być wyłączony, stąd {@code Pseudo}. */
@Pseudo
@Mixin(value = HardwareCrypt.class, remap = false)
abstract class HardwareCryptMixin {
    /** Nowsze wydanie bez tej metody ma działać po swojemu, a nie zablokować logowanie. */
    @WrapMethod(method = "hardwarePassword", require = 0)
    private String whispy$keep(Operation<String> original) {
        return AccountKey.keep(((HardwareCrypt) (Object) this).type(), original::call);
    }
}

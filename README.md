## Solution solving
Paso 1. Ingesta de datos
- valido los comandos cli
- asumo y parseo a formatos validos
Paso 2. Validar los datos
- el unico valor que valido es el amount, ya que no dice de asumir nada salvo su tipo
- si uno es invalido el archivo es invalido
Paso 3. Aplicar logica de negocios
- tanto el retiro como el depostio deben poder ser disputados, resueltos o devueltos.
- las disputas deben ser idempotentes
- crear un cliente ante un deposito o retiro
- si una cuenta esta bloqueada, puede seguir recibiendo depositos, mas no enviar dinero
- si se disputa, se mueve el dinero y se cambia el estado
-- si esta disputada, y se resuelve, se cambia el estado y se retornar los montos.
-- si esta disputada, y se devuelve, se cambia el estado y se "deshace" la trasaccion y queda bloqueada la cuenta
Paso 4. Generar output